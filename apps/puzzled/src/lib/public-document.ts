import { USE_CASE_SLUGS, useCasePath } from '@/features/marketing/components/use-case-slugs'
import { getGameSlugs } from '@/games/registry'
import { gamePath } from '@/lib/game-slug'
import { stripLocalePrefix } from '@/lib/seo/routes'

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
	const { pathname, search, host } = new URL(request.url)
	// Hosting terminates TLS before Nitro; the edge scopes this to HTTPS.
	if (search || host !== 'tryit.fun') return false
	const path = stripLocalePrefix(pathname)
	return marketInvariantPaths.has(path)
}
