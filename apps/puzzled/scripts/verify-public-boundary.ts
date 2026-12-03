import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { readdir, readFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import { locales } from '../src/lib/i18n/config'
import { localizedPath } from '../src/lib/seo/urls'
import { ASSET_PATH_PREFIX, BUILD_ASSET_PATH } from '../src/server/browser-assets'

const app = fileURLToPath(new URL('../', import.meta.url))
const publicDir = join(app, '.output/public')
const forbidden =
	/cloudflare|hetzner|backblaze|sylphx[\s_.-]+(?:events|signal)(?:\.v1)?|\b(?:org|prj|env)_fs01[a-z0-9_]*|\b(?:openai|anthropic|deepseek|mistral[ -]ai|groq|gemini|claude)\b|\b(?:gpt|gemini|claude|llama|qwen)[-_.](?:[0-9][\w.-]*|(?:opus|sonnet|haiku)[-_.][0-9][\w.-]*)|\bpuzzled(?:[._:/-][\w.:/-]*|(?!\w))/gi

// These are active on-the-wire contracts or existing state read for continuity,
// not permitted in public documents. Do not silently drop saved privacy choices,
// guest credentials, conversion deduplication, or native Connect traffic.
const browserContracts = [
	/^puzzled\.v1\.funnelservice\/recordevent$/,
	/^puzzled-(?:return-to|idempotency-key|entry-surface|signal-(?:attribution|consent))$/,
	/^puzzled:(?:signal(?:\.consent)?|consent:(?:cookie|marketing)|ads:(?:checkout-quote|sent:|conversion:)|attr:session)$/,
	/^puzzled-offline-$/,
	/^sylphx\.signal\.v1$/, // SDK default only; app supplies its own storage key.
]
const signupChunk = /\/after-sign-up-[\w-]+\.js$/
const dictionaryAsset = /^\/_build\/assets\/word-list-[\w-]+\.txt$/
export function findPublicLeaks(path: string, text: string): string[] {
	const browserJs = path.endsWith('.js') && !signupChunk.test(path)
	const dictionary = dictionaryAsset.test(path)
	return [...new Set([...text.matchAll(forbidden)].map(([hit]) => hit.toLowerCase()))].filter(
		(hit) =>
			!(browserJs && browserContracts.some((contract) => contract.test(hit))) &&
			!(dictionary && /^(?:puzzled|gemini|anthropic)$/.test(hit)),
	)
}

const textAsset = /\.(?:[cm]?js|css|html|json|map|svg|txt|webmanifest|xml)$/i
const linkedAsset =
	/["'`]((?:\/_build\/[^"'`\s]+|\.\/[^"'`\s]+)\.(?:[cm]?js|css|txt|json|map))["'`]/g
const findings = new Set<string>()
function scan(path: string, text: string) {
	for (const token of findPublicLeaks(path, text)) {
		const label = /^(?:org|prj|env)_fs01/.test(token) ? 'platform identifier' : token.slice(0, 100)
		findings.add(`${path}: forbidden ${label}`)
	}
}

async function publicAssetPaths(dir: string): Promise<string[]> {
	const entries = await readdir(dir, { recursive: true, withFileTypes: true })
	return entries
		.filter((entry) => entry.isFile() && textAsset.test(entry.name))
		.map((entry) => join(entry.parentPath, entry.name).slice(publicDir.length))
}

async function openBuild() {
	const socket = createServer()
	socket.listen(0, '127.0.0.1')
	await once(socket, 'listening')
	const address = socket.address()
	if (!address || typeof address === 'string') throw new Error('Missing loopback port')
	await new Promise<void>((resolve, reject) =>
		socket.close((error) => (error ? reject(error) : resolve())),
	)
	const base = new URL(`http://127.0.0.1:${address.port}`)
	const child = spawn('node', ['.output/server/index.mjs'], {
		cwd: app,
		env: {
			...process.env,
			SKIP_ENV_VALIDATION: 'true',
			NODE_ENV: 'production',
			SYLPHX_PUBLIC_URL: 'https://tryit.fun',
			NITRO_HOST: '127.0.0.1',
			PORT: String(address.port),
			API_INTERNAL_URL: 'http://127.0.0.1:33001',
			// Exercise the real consent-context shape even without a deployment binding.
			SYLPHX_PUBLISHABLE_KEY: 'sylphx_pk_public_boundary_fixture',
		},
		stdio: ['ignore', 'ignore', 'pipe'],
	})
	// Keep expected missing-API logs private; retain bounded startup diagnostics.
	let diagnostics = ''
	child.stderr?.on('data', (data) => {
		diagnostics = (diagnostics + data).slice(-2000)
	})
	try {
		for (let i = 0; i < 80 && child.exitCode === null; i++) {
			try {
				if ((await fetch(new URL('/api/health', base), { signal: AbortSignal.timeout(500) })).ok) {
					return { base, close: () => child.kill() }
				}
			} catch {
				// Local server is starting.
			}
			await sleep(125)
		}
		throw new Error(`Built web server did not start: ${diagnostics}`)
	} catch (error) {
		child.kill()
		throw error
	}
}

async function run(live: string | undefined) {
	const target = live ? { base: new URL(live), close: () => {} } : await openBuild()
	const { base } = target
	const assets = new Set(['/sw.js'])
	async function request(path: string, expectedStatus = 200) {
		const response = await fetch(new URL(path, base), {
			redirect: 'manual',
			signal: AbortSignal.timeout(20_000),
		})
		if (response.status !== expectedStatus)
			throw new Error(`${path}: HTTP ${response.status}, expected ${expectedStatus}`)
		for (const name of [
			'location',
			'content-security-policy',
			'set-cookie',
			'content-disposition',
		]) {
			scan(`${path} (${name})`, response.headers.get(name) ?? '')
		}
		const body = await response.text()
		scan(path, body)
		for (const [, ref] of body.matchAll(linkedAsset)) {
			const url = new URL(ref, new URL(path, base))
			if (url.origin === base.origin && url.pathname.startsWith('/_build/'))
				assets.add(url.pathname)
		}
		return { response, body }
	}
	// Use bounded concurrency so the production sweep does not spike player traffic.
	async function batch<T>(items: readonly T[], check: (item: T) => Promise<unknown>) {
		for (let i = 0; i < items.length; i += 8) await Promise.all(items.slice(i, i + 8).map(check))
	}
	try {
		const pages = new Set([
			'/',
			'/sign-in',
			'/pricing',
			'/games',
			'/archive',
			'/stats',
			'/support',
			'/not-a-public-page',
		])
		await request('/daily', 307)
		await request('/llms.txt')
		await request('/robots.txt')
		await request('/sitemap.xml')
		await batch(locales, async (locale) => {
			const privacy = localizedPath(locale, '/privacy')
			const { body } = await request(privacy)
			if (
				!body.includes('id="cookies"') ||
				!body.includes('tryit_dismissed_notices') ||
				!body.includes('tryit_currency')
			) {
				throw new Error(`${privacy}: missing cookie disclosure or current cookie names`)
			}
			await request(localizedPath(locale, '/terms'))
			const { response } = await request(localizedPath(locale, '/cookies'), 301)
			if (response.headers.get('location') !== `${privacy}#cookies`)
				throw new Error(`${locale}: wrong cookie disclosure redirect`)
			const sitemap = await request(`/sitemap.${locale}.xml`)
			for (const [, url] of sitemap.body.matchAll(/<loc>([^<]+)<\/loc>/g))
				pages.add(new URL(url).pathname)
		})
		// Main/site-wide marketing + real rendered application pages; the sitemap
		// discovers more paths automatically as locales/content are added.
		await batch([...pages], (path) => request(path, path === '/not-a-public-page' ? 404 : 200))
		const endpoints = [
			'/api/health',
			'/api/identity/oauth/config',
			'/api/consent-context',
			'/api/cross-promo',
		]
		if (live) endpoints.push('/healthz', '/readyz')
		await batch(endpoints, async (path) => {
			const { response, body } = await request(
				path,
				!live && path === '/api/identity/oauth/config' ? 503 : 200,
			)
			if (!response.headers.get('content-type')?.includes('application/json'))
				throw new Error(`${path}: expected JSON`)
			const data = JSON.parse(body)
			if (
				['/api/health', '/healthz', '/readyz'].includes(path) &&
				(Object.keys(data).length !== 1 || data.status !== 'ok')
			)
				throw new Error(`${path}: health must expose status only`)
		})
		if (!live) {
			for (const entry of await readdir(join(publicDir, '_build/assets'), {
				withFileTypes: true,
			})) {
				if (/\.(?:br|gz)$/.test(entry.name)) continue
				const path = ASSET_PATH_PREFIX + entry.name
				if (!entry.isFile() || !BUILD_ASSET_PATH.test(path)) {
					findings.add(`${path}: build asset violates BUILD_ASSET_PATH`)
				}
			}
			for (const asset of await publicAssetPaths(publicDir)) {
				if (asset.endsWith('.map')) findings.add(`${asset}: publicly served source map`)
				scan(asset, await readFile(join(publicDir, asset), 'utf8'))
				if (asset.endsWith('.js') || asset.endsWith('.css')) assets.add(asset)
			}
		}
		const checked = new Set<string>()
		while (assets.size > checked.size) {
			const pending = [...assets].filter((asset) => !checked.has(asset))
			await batch(pending, async (asset) => {
				checked.add(asset)
				if (asset.endsWith('.map')) findings.add(`${asset}: publicly served source map`)
				const { response } = await request(asset)
				if (response.headers.get('content-type')?.includes('text/html'))
					throw new Error(`${asset}: got HTML instead of an asset`)
			})
		}
		if (
			![...checked].some((asset) => asset.endsWith('.css')) ||
			![...checked].some((asset) => signupChunk.test(asset))
		) {
			throw new Error('Expected built CSS and the post-sign-up chunk')
		}
		if (findings.size) throw new Error([...findings].sort().join('\n'))
		console.log(
			`Public boundary passed: ${locales.length} locales, ${pages.size} sitemap/entry pages, ${endpoints.length} JSON endpoints and ${checked.size} served assets.`,
		)
	} finally {
		target.close()
	}
}

if (import.meta.main) await run(process.argv[2])
