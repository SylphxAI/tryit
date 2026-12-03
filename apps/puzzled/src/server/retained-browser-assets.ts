import { readFileSync } from 'node:fs'
import { logger } from '@/lib/logger'
import { PRIVATE_CACHE } from '@/lib/public-document'
import {
	assetContentType,
	BUILD_ASSET_PATH,
	publicAssetUrl,
	RETENTION_RECEIPT,
} from './browser-assets'

let assets: Record<string, string> | null | undefined
/** The image build writes the receipt only after anonymous byte verification. */
export function retainedAssetDigest() {
	if (assets === undefined) {
		try {
			assets = JSON.parse(readFileSync(RETENTION_RECEIPT, 'utf8'))
		} catch (error) {
			if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
			assets = null
		}
	}
	return assets
		? (path: string) => {
				const digest = BUILD_ASSET_PATH.test(path) && assets?.[path]
				return typeof digest === 'string' && /^sha256-[a-zA-Z0-9+/]{43}=$/.test(digest)
					? digest
					: undefined
			}
		: undefined
}

/** Nitro serves current assets locally; older hashed URLs keep working after a rollout. */
export async function retainedBrowserAsset(request: Request, read = fetch) {
	const { pathname, search } = new URL(request.url)
	if (!BUILD_ASSET_PATH.test(pathname) || search || !['GET', 'HEAD'].includes(request.method))
		return
	const expected = assetContentType(pathname)
	let upstream: Response
	try {
		upstream = await read(publicAssetUrl(pathname), {
			redirect: 'error',
			signal: AbortSignal.timeout(3000),
		})
	} catch (error) {
		logger.warn('retained-asset-read-failed', { error })
		return new Response(null, { status: 502, headers: { 'cache-control': PRIVATE_CACHE } })
	}
	if (
		upstream.status !== 200 ||
		upstream.headers.get('content-type') !== expected ||
		upstream.headers.has('set-cookie')
	) {
		await upstream.body?.cancel()
		return new Response(null, {
			status: upstream.status === 404 ? 404 : 502,
			headers: { 'cache-control': PRIVATE_CACHE },
		})
	}
	if (request.method === 'HEAD') await upstream.body?.cancel()
	return new Response(request.method === 'HEAD' ? null : upstream.body, {
		headers: {
			'content-type': expected,
			'cache-control': PRIVATE_CACHE,
			'x-content-type-options': 'nosniff',
		},
	})
}
