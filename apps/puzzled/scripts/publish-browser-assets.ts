import { createHash } from 'node:crypto'
import { readdir, readFile, writeFile } from 'node:fs/promises'
import {
	ASSET_BUCKET,
	ASSET_ENV,
	ASSET_KEY_PREFIX,
	ASSET_ORIGIN,
	ASSET_PATH_PREFIX,
	assetContentType,
	BUILD_ASSET_PATH,
	publicAssetUrl,
	RETENTION_RECEIPT,
} from '../src/server/browser-assets'

type StoredAsset = {
	object: { contentType: string; version: string; visibility: string }
	body: string
}
const sha256 = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest()

export async function publishBrowserAssets(dir: string, key: string, request = fetch) {
	async function call<T>(path: string, method = 'GET', body?: object, effect?: string) {
		const headers = new Headers({
			authorization: `Bearer ${key}`,
			'content-type': 'application/json',
		})
		if (effect) headers.set('idempotency-key', effect)
		const response = await request(ASSET_ORIGIN + path, {
			method,
			headers,
			body: body && JSON.stringify(body),
			redirect: 'error',
			signal: AbortSignal.timeout(30_000),
		})
		if (method === 'GET' && response.status === 404) return null
		if (!response.ok)
			throw new Error(`TryIt browser assets: ${method} ${path} → ${response.status}`)
		return (await response.json()) as T
	}

	const identity = await call<{ env?: string }>('/v1/whoami')
	if (identity?.env?.split('/').pop() !== ASSET_ENV)
		throw new Error('TryIt asset publisher requires a production environment key')
	const files = (await readdir(dir, { withFileTypes: true })).filter(
		(file) => !/\.(?:br|gz)$/.test(file.name),
	)
	if (!files.length) throw new Error('TryIt browser asset build is empty')
	const receipt: Record<string, string> = {}
	for (let offset = 0; offset < files.length; offset += 8) {
		await Promise.all(
			files.slice(offset, offset + 8).map(async (file) => {
				const path = ASSET_PATH_PREFIX + file.name
				if (!file.isFile() || !BUILD_ASSET_PATH.test(path))
					throw new Error(`Unexpected public build asset: ${file.name}`)
				const objectKey = ASSET_KEY_PREFIX + file.name
				const objectPath = `/v1/objects/${ASSET_BUCKET}/${objectKey}`
				const bytes = await readFile(`${dir}/${file.name}`)
				const digest = sha256(bytes)
				const contentType = assetContentType(path)
				const effect = sha256(`${objectKey}:${digest.toString('hex')}`).toString('hex')
				let stored = await call<StoredAsset>(objectPath)
				if (!stored) {
					await call(
						objectPath,
						'PUT',
						{ body: bytes.toString('base64'), contentType },
						`tryit-put-${effect}`,
					)
					stored = await call<StoredAsset>(objectPath)
				}
				if (
					!stored ||
					!sha256(Buffer.from(stored.body, 'base64')).equals(digest) ||
					stored.object.contentType !== contentType
				) {
					throw new Error(`TryIt immutable asset collision: ${file.name}`)
				}
				if (stored.object.visibility !== 'public') {
					await call(
						'/v1/object-visibilities',
						'POST',
						{
							bucketId: ASSET_BUCKET,
							key: objectKey,
							visibility: 'public',
							expectedVersion: stored.object.version,
						},
						`tryit-public-${effect}-${stored.object.version}`,
					)
				}
				const served = await request(publicAssetUrl(path), {
					redirect: 'error',
					signal: AbortSignal.timeout(30_000),
				})
				if (
					served.status !== 200 ||
					served.headers.get('content-type') !== contentType ||
					served.headers.has('set-cookie') ||
					!sha256(new Uint8Array(await served.arrayBuffer())).equals(digest)
				) {
					throw new Error(`TryIt public asset readback failed: ${file.name}`)
				}
				receipt[path] = `sha256-${digest.toString('base64')}`
			}),
		)
	}
	return receipt
}

if (import.meta.main) {
	const key = (
		await readFile(process.argv[2] ?? '/run/secrets/public_assets', 'utf8').catch(
			(error: NodeJS.ErrnoException) => {
				if (error.code !== 'ENOENT') throw error
				return ''
			},
		)
	).trim()
	const receipt = key ? await publishBrowserAssets('.output/public/_build/assets', key) : null
	await writeFile(RETENTION_RECEIPT, JSON.stringify(receipt))
	console.log(
		receipt
			? `TryIt retained assets verified: ${Object.keys(receipt).length}`
			: 'TryIt private build (no retention binding)',
	)
}
