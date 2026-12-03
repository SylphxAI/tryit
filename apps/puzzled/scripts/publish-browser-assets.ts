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

type StoredObject = {
	contentType?: string
	sha256?: string
	version?: string | number
	visibility?: string
}
const EFFECT_ID = /^[A-Za-z0-9._:-]{1,128}$/
const ERROR_CODE = /^[a-zA-Z0-9_.-]{1,64}$/
const sha256 = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest()

export async function publishBrowserAssets(dir: string, key: string, request = fetch) {
	async function call<T>(path: string, method = 'GET', body?: object, effect?: string) {
		const headers = new Headers({ authorization: `Bearer ${key}` })
		if (body !== undefined) headers.set('content-type', 'application/json')
		if (effect) {
			if (!EFFECT_ID.test(effect)) throw new Error(`TryIt invalid Sylphx-Effect-Id: ${effect}`)
			headers.set('sylphx-effect-id', effect)
		}
		const response = await request(ASSET_ORIGIN + path, {
			method,
			headers,
			body: body === undefined ? undefined : JSON.stringify(body),
			redirect: 'error',
			signal: AbortSignal.timeout(30_000),
		})
		if (method === 'GET' && response.status === 404) return null
		if (!response.ok) {
			const payload = (await response.json().catch(() => null)) as {
				error?: { code?: unknown }
			} | null
			const code =
				typeof payload?.error?.code === 'string' && ERROR_CODE.test(payload.error.code)
					? ` (${payload.error.code})`
					: ''
			throw new Error(`TryIt browser assets: ${method} ${path} → ${response.status}${code}`)
		}
		return (await response.json()) as T
	}

	async function readPublic(url: string) {
		return request(url, {
			headers: { 'cache-control': 'no-cache' },
			redirect: 'error',
			signal: AbortSignal.timeout(30_000),
		})
	}

	async function verifyPublicResponse(
		response: Response,
		contentType: string,
		digest: Buffer,
	): Promise<boolean> {
		return (
			response.status === 200 &&
			response.headers.get('content-type') === contentType &&
			!response.headers.has('set-cookie') &&
			sha256(new Uint8Array(await response.arrayBuffer())).equals(digest)
		)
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
				const publicUrl = publicAssetUrl(path)
				const bytes = await readFile(`${dir}/${file.name}`)
				const digest = sha256(bytes)
				const digestHex = digest.toString('hex')
				const contentType = assetContentType(path)
				const effect = sha256(`${objectKey}:${digestHex}`).toString('hex')

				const existing = await readPublic(publicUrl)
				if (existing.status === 200) {
					if (!(await verifyPublicResponse(existing, contentType, digest))) {
						throw new Error(`TryIt immutable asset collision: ${file.name}`)
					}
					receipt[path] = `sha256-${digest.toString('base64')}`
					return
				}
				await existing.body?.cancel()
				if (existing.status !== 404) {
					throw new Error(`TryIt public asset probe failed: ${file.name} → ${existing.status}`)
				}

				const uploaded = await call<{ object?: StoredObject }>(
					objectPath,
					'PUT',
					{ body: bytes.toString('base64'), contentType },
					`tryit-put-${effect}`,
				)
				const stored = uploaded?.object
				const version =
					stored?.version !== undefined && stored?.version !== null ? String(stored.version) : ''
				if (
					!stored ||
					!version ||
					stored.sha256 !== `sha256:${digestHex}` ||
					stored.contentType !== contentType
				) {
					throw new Error(`TryIt immutable asset collision: ${file.name}`)
				}
				if (stored.visibility !== 'public') {
					await call(
						'/v1/object-visibilities',
						'POST',
						{
							bucketId: ASSET_BUCKET,
							key: objectKey,
							visibility: 'public',
							expectedVersion: version,
						},
						`tryit-public-${effect}-${version}`,
					)
				}
				const served = await readPublic(publicUrl)
				if (!(await verifyPublicResponse(served, contentType, digest))) {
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
