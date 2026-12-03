import { expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { publishBrowserAssets } from '../../scripts/publish-browser-assets'
import { ASSET_BUCKET, ASSET_ENV, ASSET_ORIGIN } from './browser-assets'

const EFFECT_ID = /^[A-Za-z0-9._:-]{1,128}$/

async function withAssets(files: Record<string, string>, run: (dir: string) => Promise<void>) {
	const dir = await mkdtemp(join(tmpdir(), 'tryit-assets-'))
	try {
		for (const [name, content] of Object.entries(files)) {
			await writeFile(join(dir, name), content)
		}
		await run(dir)
	} finally {
		await rm(dir, { recursive: true, force: true })
	}
}

test('publishes unretained assets with Sylphx-Effect-Id and verifies anonymous readback', async () => {
	const body = 'export default 42;\n'
	const digest = createHash('sha256').update(body).digest()
	const file = '__unported_-DE2mFy5j.js'
	const calls: Array<{ method: string; url: string; effectId: string | null }> = []
	let isPublic = false

	const mockFetch = (async (input: string | URL | Request, init?: RequestInit) => {
		const url = String(input)
		const method = init?.method ?? 'GET'
		const headers = new Headers(init?.headers)
		calls.push({ method, url, effectId: headers.get('sylphx-effect-id') })

		if (url === `${ASSET_ORIGIN}/v1/whoami`) {
			return Response.json({ env: `orgs/o/projects/p/envs/${ASSET_ENV}` })
		}
		if (url === `${ASSET_ORIGIN}/v1/public/objects/${ASSET_ENV}/${ASSET_BUCKET}/solid/${file}`) {
			if (!isPublic) return new Response(null, { status: 404 })
			return new Response(body, {
				status: 200,
				headers: { 'content-type': 'text/javascript; charset=utf-8' },
			})
		}
		if (url === `${ASSET_ORIGIN}/v1/objects/${ASSET_BUCKET}/solid/${file}` && method === 'PUT') {
			expect(headers.get('sylphx-effect-id')).toMatch(EFFECT_ID)
			expect(headers.has('idempotency-key')).toBe(false)
			return Response.json({
				object: {
					contentType: 'text/javascript; charset=utf-8',
					sha256: `sha256:${digest.toString('hex')}`,
					version: '1',
					visibility: 'private',
				},
			})
		}
		if (url === `${ASSET_ORIGIN}/v1/object-visibilities` && method === 'POST') {
			expect(headers.get('sylphx-effect-id')).toMatch(EFFECT_ID)
			expect(JSON.parse(String(init?.body))).toEqual({
				bucketId: ASSET_BUCKET,
				key: `solid/${file}`,
				visibility: 'public',
				expectedVersion: '1',
			})
			isPublic = true
			return Response.json({ object: { visibility: 'public', version: '1' } })
		}
		throw new Error(`unexpected request: ${method} ${url}`)
	}) as typeof fetch

	await withAssets({ [file]: body, [`${file}.br`]: 'compressed' }, async (dir) => {
		const receipt = await publishBrowserAssets(dir, 'sylphx_sk_test', mockFetch)
		expect(receipt).toEqual({
			[`/_build/assets/${file}`]: `sha256-${digest.toString('base64')}`,
		})
	})

	expect(calls.map((c) => `${c.method} ${new URL(c.url).pathname}`)).toEqual([
		'GET /v1/whoami',
		`GET /v1/public/objects/${ASSET_ENV}/${ASSET_BUCKET}/solid/${file}`,
		`PUT /v1/objects/${ASSET_BUCKET}/solid/${file}`,
		'POST /v1/object-visibilities',
		`GET /v1/public/objects/${ASSET_ENV}/${ASSET_BUCKET}/solid/${file}`,
	])
})

test('reuses already-public identical assets without Data writes and refuses collisions', async () => {
	const body = 'body{color:red}\n'
	const digest = createHash('sha256').update(body).digest()
	const file = 'entry-client-BDEAbFbf.css'
	const methods: string[] = []

	const okFetch = (async (input: string | URL | Request, init?: RequestInit) => {
		const url = String(input)
		methods.push(`${init?.method ?? 'GET'} ${new URL(url).pathname}`)
		if (url === `${ASSET_ORIGIN}/v1/whoami`) {
			return Response.json({ env: ASSET_ENV })
		}
		return new Response(body, {
			status: 200,
			headers: { 'content-type': 'text/css; charset=utf-8' },
		})
	}) as typeof fetch

	await withAssets({ [file]: body }, async (dir) => {
		const receipt = await publishBrowserAssets(dir, 'sylphx_sk_test', okFetch)
		expect(receipt[`/_build/assets/${file}`]).toBe(`sha256-${digest.toString('base64')}`)
	})
	expect(methods).toEqual([
		'GET /v1/whoami',
		`GET /v1/public/objects/${ASSET_ENV}/${ASSET_BUCKET}/solid/${file}`,
	])

	const badFetch = (async (input: string | URL | Request) => {
		const url = String(input)
		if (url === `${ASSET_ORIGIN}/v1/whoami`) return Response.json({ env: ASSET_ENV })
		return new Response('tampered', {
			status: 200,
			headers: { 'content-type': 'text/css; charset=utf-8' },
		})
	}) as typeof fetch

	await withAssets({ [file]: body }, async (dir) => {
		await expect(publishBrowserAssets(dir, 'sylphx_sk_test', badFetch)).rejects.toThrow(
			`TryIt immutable asset collision: ${file}`,
		)
	})
})

test('surfaces safe Sylphx error codes on Data failures', async () => {
	const file = 'chunk-12345678.js'
	const failFetch = (async (input: string | URL | Request, init?: RequestInit) => {
		const url = String(input)
		if (url === `${ASSET_ORIGIN}/v1/whoami`) return Response.json({ env: ASSET_ENV })
		if ((init?.method ?? 'GET') === 'GET') return new Response(null, { status: 404 })
		return Response.json(
			{ error: { code: 'effect_id_required', message: 'secret details' } },
			{ status: 400 },
		)
	}) as typeof fetch

	await withAssets({ [file]: 'export {};' }, async (dir) => {
		await expect(publishBrowserAssets(dir, 'sylphx_sk_test', failFetch)).rejects.toThrow(
			`TryIt browser assets: PUT /v1/objects/${ASSET_BUCKET}/solid/${file} → 400 (effect_id_required)`,
		)
	})
})
