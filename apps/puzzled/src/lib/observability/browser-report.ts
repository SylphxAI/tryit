import { locales } from '../i18n/config'

export const RELAY_PATH = '/api/observability/errors'
export const MAX_BODY_BYTES = 32 * 1024
export const MAX_BREADCRUMBS = 15
export const RELAY_TIMEOUT_MS = 2400
const MAX_DYNAMIC_DEPTH = 4

const knownStaticRoutes = [
	'/',
	'/admin',
	'/admin/analytics',
	'/admin/announcements',
	'/admin/audit-logs',
	'/admin/dlq',
	'/admin/experiments',
	'/admin/games',
	'/admin/settings',
	'/admin/system',
	'/archive',
	'/challenge',
	'/changelog',
	'/daily',
	'/delete-account',
	'/family/join',
	'/forgot-password',
	'/games',
	'/leaderboard',
	'/pricing',
	'/privacy',
	'/profile',
	'/reset-password',
	'/settings',
	'/settings/account',
	'/settings/notifications',
	'/settings/preferences',
	'/settings/privacy',
	'/settings/profile',
	'/settings/security',
	'/settings/subscription',
	'/sign-in',
	'/signup',
	'/stats',
	'/support',
	'/terms',
	'/tokushoho',
	'/unsubscribe',
	'/use-cases/daily-word-and-logic-puzzles-online',
	'/use-cases/family-brain-games-no-ads',
	'/use-cases/quick-brain-break-no-sign-up',
	'/verify-email',
	'/vs',
] as const

export type Route = string
const localeSegments = new Set<string>(locales)
const staticRoutes = new Set<string>(knownStaticRoutes)
const SAFE_STATIC_SEGMENT = /^[a-z][a-z0-9-]{0,31}$/
const HEX_OR_DIGITS_ID = /^(?:[0-9a-f]{8,}|.*-[0-9a-f]{6,}|.*\d{4,}.*)$/i

function normalizeSegment(segment: string): string {
	if (SAFE_STATIC_SEGMENT.test(segment) && !HEX_OR_DIGITS_ID.test(segment)) {
		return segment
	}
	return '[param]'
}

/**
 * Resolve a PII-free route template. Known routes resolve to their canonical
 * template; unlisted routes structurally templatize ID-like segments instead
 * of collapsing to `'unknown'`.
 */
export function routeTemplate(pathname: string): Route {
	const cleaned = pathname.split(/[?#]/, 1)[0]?.replace(/\/+$/, '') ?? ''
	const parts = cleaned.split('/').filter(Boolean)
	if (parts[0] && localeSegments.has(parts[0])) parts.shift()
	if (parts.length === 0) return '/'
	if (parts.length === 2 && parts[1]) {
		if (parts[0] === 'games') return '/games/[slug]'
		if (parts[0] === 'r') return '/r/[shareId]'
		if (parts[0] === 'vs') return '/vs/[rival]'
	}
	if (parts.length === 3 && parts[0] === 'admin' && parts[1] === 'games' && parts[2]) {
		return '/admin/games/[slug]'
	}
	const joined = `/${parts.join('/')}`
	if (staticRoutes.has(joined)) return joined
	if (parts.length === 2 && parts[0] === 'use-cases' && parts[1]) {
		return '/use-cases/[slug]'
	}
	const normalized = parts.slice(0, MAX_DYNAMIC_DEPTH).map(normalizeSegment)
	if (parts.length > MAX_DYNAMIC_DEPTH) normalized.push('[...]')
	return `/${normalized.join('/')}`
}

const clickSelectors = ['button', 'link', 'role=button', 'role=link', 'summary'] as const
export type ClickSelector = (typeof clickSelectors)[number]
export const mediaSelectors = ['img', 'audio', 'video'] as const
export type MediaSelector = (typeof mediaSelectors)[number]
const boundaries = ['admin', 'auth', 'game-page', 'global', 'locale', 'main-layout'] as const
export type Boundary = (typeof boundaries)[number]
export const cspSelectors = [
	'script-src',
	'script-src-elem',
	'script-src-attr',
	'style-src',
	'style-src-elem',
	'style-src-attr',
	'connect-src',
	'img-src',
	'font-src',
	'media-src',
	'frame-src',
	'worker-src',
	'object-src',
	'form-action',
	'frame-ancestors',
	'default-src',
	'other',
] as const

const selectors = {
	UncaughtError: ['window'],
	UnhandledRejection: ['window'],
	BoundaryError: boundaries,
	MediaError: mediaSelectors,
	EmptyMediaSource: mediaSelectors,
	IneffectiveClick: clickSelectors,
	CSPViolation: cspSelectors,
} as const
export type IssueType = keyof typeof selectors
export const messages: Record<IssueType, string> = {
	UncaughtError: 'Uncaught browser exception',
	UnhandledRejection: 'Unhandled promise rejection',
	BoundaryError: 'Application error boundary',
	MediaError: 'Media failed to load',
	EmptyMediaSource: 'Media has an empty source',
	IneffectiveClick: 'Repeated click without an observed effect',
	CSPViolation: 'Content Security Policy violation',
}
export type Issue = {
	[K in IssueType]: { type: K; selector: (typeof selectors)[K][number] }
}[IssueType]
export type Crumb = { route: Route } & (
	| { kind: 'navigation' }
	| { kind: 'click'; selector: ClickSelector }
	| { kind: 'http'; status: number }
)

export type ErrorCausality = {
	error_code: string
	error_reason: string
	chunk?: string
	route_template: Route
	status_code?: number
	trace_id?: string
}

export type RawErrorDetail = {
	error?: unknown
	message?: string
	filename?: string
	lineno?: number
	colno?: number
	mediaCode?: number
	statusCode?: number
	traceId?: string
}

const KNOWN_ERROR_NAMES = new Set([
	'TypeError',
	'ReferenceError',
	'RangeError',
	'SyntaxError',
	'URIError',
	'EvalError',
	'DOMException',
	'AbortError',
	'SecurityError',
	'QuotaExceededError',
	'NetworkError',
	'ConnectError',
	'ChunkLoadError',
	'Error',
])

const SAFE_ERROR_CODE = /^[A-Za-z][A-Za-z0-9_]{1,47}$/
const SAFE_ERROR_REASON = /^[a-z][a-z0-9_-]{1,63}$/
const FIRST_PARTY_CHUNK =
	/(?:^|[\s(])(?:https?:\/\/[^/\s)]+)?\/(?:_build\/)?assets\/([A-Za-z0-9._-]{1,80}\.(?:m?js|css))(?::(\d+):(\d+))?/i
const HEX_32 = /^[0-9a-f]{32}$/
const TRACEPARENT = /^00-([0-9a-f]{32})-[0-9a-f]{16}-[0-9a-f]{2}$/

export function contains<T extends string>(values: readonly T[], value: unknown): value is T {
	return values.some((item) => item === value)
}

/** Extract only first-party Vite/Nitro build bundle chunk identifiers; never arbitrary paths. */
export function extractChunk(source?: string | null): string | undefined {
	if (!source) return undefined
	const match = FIRST_PARTY_CHUNK.exec(source)
	if (!match?.[1]) return undefined
	return match[2] && match[3] ? `${match[1]}:${match[2]}:${match[3]}` : match[1]
}

/** Validate a bare 32-hex `x-request-id` or extract `trace_id` from W3C `traceparent`. */
export function sanitizeTraceId(raw?: string | null): string | undefined {
	if (!raw) return undefined
	const trimmed = raw.trim().toLowerCase()
	const candidate = TRACEPARENT.exec(trimmed)?.[1] ?? (HEX_32.test(trimmed) ? trimmed : undefined)
	if (!candidate || /^0+$/.test(candidate)) return undefined
	return candidate
}

export function sanitizeStatusCode(raw: unknown): number | undefined {
	return typeof raw === 'number' && Number.isInteger(raw) && raw >= 100 && raw <= 599
		? raw
		: undefined
}

function readErrorProps(error: unknown): {
	name?: string
	message?: string
	stack?: string
	code?: string
	status?: number
} {
	if (error instanceof Error) {
		const extra = error as Error & { code?: unknown; status?: unknown; statusCode?: unknown }
		return {
			name: error.name,
			message: error.message,
			stack: error.stack,
			code: typeof extra.code === 'string' ? extra.code : undefined,
			status: sanitizeStatusCode(extra.status ?? extra.statusCode),
		}
	}
	if (error && typeof error === 'object') {
		const obj = error as Record<string, unknown>
		return {
			name: typeof obj.name === 'string' ? obj.name : undefined,
			message: typeof obj.message === 'string' ? obj.message : undefined,
			stack: typeof obj.stack === 'string' ? obj.stack : undefined,
			code: typeof obj.code === 'string' ? obj.code : undefined,
			status: sanitizeStatusCode(obj.status ?? obj.statusCode),
		}
	}
	if (typeof error === 'string') return { message: error }
	return {}
}

function classifyJsReason(name: string | undefined, message: string, fallback: string): string {
	const lower = message.toLowerCase()
	if (
		name === 'ChunkLoadError' ||
		lower.includes('dynamically imported module') ||
		lower.includes('loading chunk') ||
		lower.includes('loading css chunk')
	) {
		return 'chunk_load_failed'
	}
	if (lower.includes('hydrat')) return 'hydration_mismatch'
	if (name === 'AbortError' || lower.includes('aborted')) return 'request_aborted'
	if (
		name === 'NetworkError' ||
		lower.includes('failed to fetch') ||
		lower.includes('load failed') ||
		lower.includes('networkerror') ||
		lower.includes('network request failed')
	) {
		return 'network_fetch_failed'
	}
	if (
		name === 'QuotaExceededError' ||
		name === 'SecurityError' ||
		lower.includes('quota') ||
		lower.includes('localstorage') ||
		lower.includes('sessionstorage')
	) {
		return 'storage_blocked'
	}
	if (
		lower.includes('cannot read propert') ||
		lower.includes('undefined is not an object') ||
		lower.includes('null is not an object') ||
		lower.includes('cannot destructure')
	) {
		return 'null_deref'
	}
	if (lower.includes('is not a function')) return 'not_a_function'
	if (name === 'SyntaxError' && (lower.includes('json') || lower.includes('unexpected token'))) {
		return 'json_parse_failed'
	}
	if (name === 'ConnectError') return 'connect_rpc_error'
	return fallback
}

function mediaReason(selector: MediaSelector, code?: number): { code: string; reason: string } {
	switch (code) {
		case 1:
			return { code: 'MEDIA_ERR_ABORTED', reason: 'media_err_aborted' }
		case 2:
			return { code: 'MEDIA_ERR_NETWORK', reason: 'media_err_network' }
		case 3:
			return { code: 'MEDIA_ERR_DECODE', reason: 'media_err_decode' }
		case 4:
			return { code: 'MEDIA_ERR_SRC_NOT_SUPPORTED', reason: 'media_err_src_not_supported' }
		default:
			return { code: 'MEDIA_LOAD_FAILED', reason: `${selector}_load_failed` }
	}
}

/**
 * Derive PII-free high-cardinality causality (`error_code`, `error_reason`, `chunk`,
 * `route_template`, `status_code`, `trace_id`) without ever echoing raw error text or PII.
 */
export function classifyBrowserCausality(
	issue: Issue,
	route: Route,
	detail: RawErrorDetail = {},
): ErrorCausality {
	const props = readErrorProps(detail.error)
	const combinedMessage = props.message ?? detail.message ?? ''
	const filenameSource = detail.filename
		? detail.lineno
			? `${detail.filename}:${detail.lineno}:${detail.colno ?? 0}`
			: detail.filename
		: undefined
	const chunk = extractChunk(filenameSource) ?? extractChunk(props.stack)
	const status_code = sanitizeStatusCode(detail.statusCode ?? props.status)
	const trace_id = sanitizeTraceId(detail.traceId)

	let error_code: string
	let error_reason: string
	switch (issue.type) {
		case 'MediaError': {
			const media = mediaReason(issue.selector, detail.mediaCode)
			error_code = media.code
			error_reason = media.reason
			break
		}
		case 'EmptyMediaSource':
			error_code = 'EMPTY_MEDIA_SOURCE'
			error_reason = `empty_${issue.selector}_src`
			break
		case 'CSPViolation':
			error_code = 'CSP_VIOLATION'
			error_reason = `csp_${issue.selector}`
			break
		case 'IneffectiveClick':
			error_code = 'INEFFECTIVE_CLICK'
			error_reason = `ineffective_click_${issue.selector.replace('=', '_')}`
			break
		case 'BoundaryError': {
			error_reason = classifyJsReason(props.name, combinedMessage, `boundary_${issue.selector}`)
			error_code =
				error_reason === 'chunk_load_failed'
					? 'ChunkLoadError'
					: props.code && SAFE_ERROR_CODE.test(props.code)
						? props.code
						: props.name && KNOWN_ERROR_NAMES.has(props.name)
							? props.name
							: 'BOUNDARY_ERROR'
			break
		}
		case 'UnhandledRejection': {
			error_reason = classifyJsReason(props.name, combinedMessage, 'unclassified_rejection')
			error_code =
				error_reason === 'chunk_load_failed'
					? 'ChunkLoadError'
					: props.code && SAFE_ERROR_CODE.test(props.code)
						? props.code
						: props.name && KNOWN_ERROR_NAMES.has(props.name)
							? props.name
							: 'UNHANDLED_REJECTION'
			break
		}
		case 'UncaughtError': {
			error_reason = classifyJsReason(props.name, combinedMessage, 'unclassified_exception')
			error_code =
				error_reason === 'chunk_load_failed'
					? 'ChunkLoadError'
					: props.code && SAFE_ERROR_CODE.test(props.code)
						? props.code
						: props.name && KNOWN_ERROR_NAMES.has(props.name)
							? props.name
							: 'UNCAUGHT_ERROR'
			break
		}
	}

	return {
		error_code: SAFE_ERROR_CODE.test(error_code) ? error_code : issue.type,
		error_reason: SAFE_ERROR_REASON.test(error_reason) ? error_reason : 'unclassified_exception',
		...(chunk ? { chunk } : {}),
		route_template: route,
		...(status_code !== undefined ? { status_code } : {}),
		...(trace_id ? { trace_id } : {}),
	}
}

/** Encode collector-owned PII-free causality fields in the relay wire format. */
export function encodeBrowserReport(
	issue: Issue,
	route: Route,
	crumbs: readonly Crumb[],
	causality?: ErrorCausality,
) {
	const { type, selector } = issue
	if (!Object.hasOwn(selectors, type) || !contains(selectors[type] as readonly string[], selector))
		return undefined
	const resolved = causality ?? classifyBrowserCausality(issue, route)
	const status_code = sanitizeStatusCode(resolved.status_code)
	const trace_id = sanitizeTraceId(resolved.trace_id)
	const tags: Record<string, string> = {
		selector,
		route_template: resolved.route_template,
		error_code: resolved.error_code,
		error_reason: resolved.error_reason,
		...(resolved.chunk ? { chunk: resolved.chunk } : {}),
		...(status_code !== undefined ? { status_code: String(status_code) } : {}),
		...(trace_id ? { trace_id } : {}),
	}
	return {
		type,
		message: `${messages[type]} [${resolved.error_code}:${resolved.error_reason}]`,
		path: resolved.route_template,
		route_template: resolved.route_template,
		error_code: resolved.error_code,
		error_reason: resolved.error_reason,
		...(resolved.chunk ? { chunk: resolved.chunk } : {}),
		...(status_code !== undefined ? { status_code } : {}),
		...(trace_id ? { trace_id } : {}),
		tags,
		breadcrumbs: crumbs.map((crumb) => ({
			category: crumb.kind,
			message:
				crumb.kind === 'http'
					? `${crumb.route} ${crumb.status}`
					: crumb.kind === 'click'
						? `${crumb.route} ${crumb.selector}`
						: crumb.route,
		})),
	}
}
