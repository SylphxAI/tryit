/**
 * The browser error relay: `POST <relay path>` on this app's own origin.
 *
 * The browser holds no Observability key (direct capture needs a publishable
 * key with observability:ingest), so it posts a small report here. The server
 * captures it with the environment key. The report is bounded, same-origin only, rate limited per
 * client; the service scrubs it before storing.
 */

import { env } from '../env'
import { resolveSiteOrigin } from '../site-origin'
import { sanitizeStatusCode, sanitizeTraceId } from './browser-report'
import { type Breadcrumb, captureException } from './capture'

const MAX_BODY_BYTES = 32_768
const WINDOW_MS = 60_000
const PER_WINDOW = 20
const recent = new Map<string, { start: number; count: number }>()

export type BrowserErrorReport = {
	type?: string
	message?: string
	stack?: string
	/** Page path without query string. */
	path?: string
	route_template?: string
	error_code?: string
	error_reason?: string
	chunk?: string
	status_code?: number
	trace_id?: string
	breadcrumbs?: Breadcrumb[]
	/** Free-form tags from the page (boundary name, digest). */
	tags?: Record<string, string>
}

function limited(client: string, now = Date.now()): boolean {
	if (recent.size > 5000) recent.clear()
	const entry = recent.get(client)
	if (!entry || now - entry.start > WINDOW_MS) {
		recent.set(client, { start: now, count: 1 })
		return false
	}
	entry.count += 1
	return entry.count > PER_WINDOW
}

/** Clears the per-client window so each test starts from an empty limiter. */
export function resetRelayLimiter(): void {
	recent.clear()
}

function text(value: unknown, max: number): string | undefined {
	return typeof value === 'string' && value.trim() ? value.slice(0, max) : undefined
}

function sameOrigin(request: Request): boolean {
	const site = request.headers.get('sec-fetch-site')
	if (site !== null && site !== 'same-origin') return false
	const origin = request.headers.get('origin')
	if (!origin || origin === 'null') return false
	// The public edge sets these headers before rewriting Host to the web service.
	// Lists are ambiguous here; do not use the canonical resolver's first-value fallback.
	for (const name of ['origin', 'host', 'x-forwarded-host', 'x-forwarded-proto']) {
		if (request.headers.get(name)?.includes(',')) return false
	}
	try {
		const supplied = new URL(origin)
		if (supplied.origin !== origin) return false
		return (
			origin ===
			resolveSiteOrigin(
				{
					host: request.headers.get('host'),
					forwardedHost: request.headers.get('x-forwarded-host'),
					forwardedProto: request.headers.get('x-forwarded-proto'),
					configuredUrl: env.SYLPHX_PUBLIC_URL,
					nodeEnv: env.NODE_ENV,
					port: env.PORT,
				},
				'request',
			)
		)
	} catch {
		return false
	}
}

/** Handles one relay request; the route file only exports `POST = relayBrowserError`. */
export async function relayBrowserError(request: Request): Promise<Response> {
	if (!sameOrigin(request)) return new Response(null, { status: 403 })
	const client =
		request.headers.get('x-forwarded-for')?.split(',')[0]?.trim() ||
		request.headers.get('x-real-ip') ||
		'unknown'
	if (limited(client)) return new Response(null, { status: 429 })
	const raw = await request.text().catch(() => '')
	if (!raw || raw.length > MAX_BODY_BYTES) return new Response(null, { status: 413 })
	let report: BrowserErrorReport
	try {
		report = JSON.parse(raw) as BrowserErrorReport
	} catch {
		return new Response(null, { status: 400 })
	}
	const message = text(report.message, 2000)
	if (!message) return new Response(null, { status: 400 })
	const tags: Record<string, string> = { source: 'browser' }
	for (const [key, value] of Object.entries(report.tags ?? {}).slice(0, 16)) {
		const clean = text(value, 200)
		if (clean) tags[key.slice(0, 64)] = clean
	}
	const routeTemplate = text(report.route_template ?? report.path, 500)
	const errorCode = text(report.error_code, 64)
	const errorReason = text(report.error_reason, 128)
	const chunk = text(report.chunk, 128)
	const statusCode = sanitizeStatusCode(report.status_code)
	const traceId = sanitizeTraceId(report.trace_id ?? report.tags?.trace_id)
	if (routeTemplate) tags.route_template = routeTemplate
	if (errorCode) tags.error_code = errorCode
	if (errorReason) tags.error_reason = errorReason
	if (chunk) tags.chunk = chunk
	if (statusCode !== undefined) tags.status_code = String(statusCode)
	if (traceId) tags.trace_id = traceId
	const breadcrumbs = Array.isArray(report.breadcrumbs)
		? report.breadcrumbs.slice(-30).flatMap((crumb) => {
				const crumbMessage = text(crumb?.message, 500)
				return crumbMessage
					? [
							{
								category: text(crumb.category, 64),
								message: crumbMessage,
								timestamp: text(crumb.timestamp, 40),
							},
						]
					: []
			})
		: []
	const error = new Error(message)
	await captureException(error, {
		service: `${process.env.SYLPHX_SERVICE_NAME || 'web'}-browser`,
		exceptionType: text(report.type, 200) ?? 'Error',
		stack: text(report.stack, 16_000) ?? '',
		route: routeTemplate,
		traceId,
		breadcrumbs,
		tags,
	})
	return new Response(null, { status: 204 })
}
