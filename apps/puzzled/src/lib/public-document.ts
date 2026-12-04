import { USE_CASE_SLUGS, useCasePath } from '@/features/marketing/components/use-case-slugs'
import { getGameSlugs } from '@/games/registry'
import { gamePath } from '@/lib/game-slug'
import { stripLocalePrefix } from '@/lib/seo/routes'
import { PRODUCTION_SITE_ORIGIN } from '@/lib/site-origin'

export const PRIVATE_CACHE = 'private, no-store'

// Include selectors in both private and public variants. The shared edge must
// also bypass these requests before lookup (Cloudflare does not key on Vary).
const privateSelectors = [
	'cookie',
	'authorization',
	'proxy-authorization',
	'x-server-id',
	'x-server-instance',
	'range',
]
export const DOCUMENT_VARY = privateSelectors.join(', ')

const marketInvariantPaths = new Set([
	'/',
	'/games',
	...getGameSlugs().map(gamePath),
	'/vs',
	...USE_CASE_SLUGS.map(useCasePath),
])
export function isAnonymousGet(request: Request): boolean {
	return request.method === 'GET' && !privateSelectors.some((name) => request.headers.has(name))
}

export function isSharedDocumentRequest(request: Request): boolean {
	if (!isAnonymousGet(request)) return false
	const { origin, pathname, search } = new URL(request.url)
	if (search || !marketInvariantPaths.has(stripLocalePrefix(pathname))) return false

	// Hosting terminates TLS and replaces the listener authority. Match the
	// ingress-managed public authority (also used by Sylphx Auth), not a bare
	// forwarded host or the configured SEO origin.
	const edge = request.headers.get('sylphx-edge')
	const host = request.headers.get('x-forwarded-host')
	const protocol = request.headers.get('x-forwarded-proto')
	if (edge !== null || host !== null || protocol !== null) {
		return (
			edge === 'public' && host === new URL(PRODUCTION_SITE_ORIGIN).host && protocol === 'https'
		)
	}
	return origin === PRODUCTION_SITE_ORIGIN
}
