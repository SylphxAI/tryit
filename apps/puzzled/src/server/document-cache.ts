import { nextProductDayStart } from '@/lib/product-day'
import {
	DOCUMENT_VARY,
	isAnonymousGet,
	isSharedDocumentRequest,
	PRIVATE_CACHE,
} from '@/lib/public-document'
import { secureSharedDocument } from './shared-document-csp'

type AssetDigest = Parameters<typeof secureSharedDocument>[2]

export async function documentResponse(
	request: Request,
	response: Response,
	assetDigest?: AssetDigest,
	startedAt = new Date(),
	now = Date.now,
) {
	const headers = new Headers(response.headers)
	const contentType = headers.get('content-type')?.split(';')[0]
	const isHtml = contentType === 'text/html'
	const anonymous = isAnonymousGet(request)
	const cookie = headers.has('set-cookie')
	const previous = headers.get('cache-control')
	const expires = headers.get('expires')

	if (isHtml || previous?.startsWith('public,')) headers.append('Vary', DOCUMENT_VARY)
	if (
		!anonymous ||
		cookie ||
		isHtml ||
		response.status !== 200 ||
		!previous?.startsWith('public,')
	) {
		headers.set('Cache-Control', PRIVATE_CACHE)
		headers.delete('CDN-Cache-Control')
		headers.delete('Cloudflare-CDN-Cache-Control')
		headers.delete('Expires')
	}

	const withHeaders = (body: BodyInit | null) =>
		new Response(body, {
			status: response.status,
			statusText: response.statusText,
			headers,
		})

	if (
		!assetDigest ||
		previous !== null ||
		!isHtml ||
		response.status !== 200 ||
		cookie ||
		!isSharedDocumentRequest(request) ||
		headers.has('content-encoding') ||
		headers.get('vary')?.includes('*') ||
		headers.has('location') ||
		!response.body
	) {
		return withHeaders(response.body)
	}
	const csp = headers.get('content-security-policy')
	const nonce = csp?.match(/(?:^|; )script-src [^;]*'nonce-([a-zA-Z0-9+/=]+)'/)?.[1]
	if (!csp || !nonce) return withHeaders(response.body)
	const body = await response.text()
	const secured = secureSharedDocument(body, nonce, assetDigest)
	// Never retain a representation from the previous product day, even for
	// a render whose first await straddles the reset. No stale serving.
	const freshUntil = Math.min(
		nextProductDayStart(startedAt).getTime(),
		expires === null ? Infinity : Date.parse(expires),
	)
	const ttl = Math.min(300, Math.floor((freshUntil - now()) / 1000))
	if (!secured || !Number.isFinite(ttl) || ttl < 1) return withHeaders(body)

	headers.set(
		'Content-Security-Policy',
		csp.replace(/\bscript-src [^;]+/, `script-src 'strict-dynamic' ${secured.sources}`),
	)
	headers.set(
		'Cache-Control',
		`public, max-age=0, s-maxage=${ttl}, must-revalidate, stale-if-error=0, no-transform`,
	)
	for (const name of ['content-length', 'etag', 'last-modified', 'link']) headers.delete(name)
	return withHeaders(secured.html)
}
