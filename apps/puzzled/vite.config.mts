import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import type catalogue from '../../config/commercial/catalogue.json'
import { solidStart } from '@solidjs/start/config'
import tailwindcss from '@tailwindcss/vite'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

const commercialCatalogue = fileURLToPath(new URL('../../config/commercial/catalogue.json', import.meta.url))

export default defineConfig({
	resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
	build: { target: 'es2022' },
	plugins: [
		{
			name: 'tryit:browser-message-catalogue',
			enforce: 'pre',
			resolveId(source, importer) {
				// Keep the complete server registry out of the browser graph even
				// when the bundler cannot prove a module initializer has no effects.
				if (this.environment.config.consumer !== 'client' || source !== './messages') return
				if (!importer?.endsWith('/src/lib/i18n/translate.ts')) return
				return fileURLToPath(new URL('./src/lib/i18n/browser-catalogue.ts', import.meta.url))
			},
		},
		{
			name: 'tryit:public-commercial-catalogue',
			enforce: 'pre',
			async load(id) {
				if (this.environment.config.consumer !== 'client' || id !== commercialCatalogue) return
				// Only public seller facts, list prices and family size reach the browser.
				const { seller, plans } = JSON.parse(await readFile(id, 'utf8')) as typeof catalogue
				return JSON.stringify({
					seller: {
						legal_name: seller.legal_name,
						company_number: seller.company_number,
						vat_number: seller.vat_number,
					},
					plans: plans.map(({ plan_id, unit_amounts, grants }) => ({
						plan_id,
						unit_amounts,
						grants: { seats: grants.seats },
					})),
				})
			},
		},
		tailwindcss(),
		solidStart({ middleware: './src/middleware.ts' }),
		{
			name: 'tryit:safe-chunk-filenames',
			configResolved(config) {
				// Sylphx Objects rejects keys containing `..` (SolidStart catch-all
				// routes like `[...unported].tsx` otherwise emit `_...unported_-<hash>.js`).
				for (const env of Object.values(config.environments)) {
					const output = env.build.rolldownOptions?.output
					const outputs = Array.isArray(output) ? output : output ? [output] : []
					for (const item of outputs) {
						const prev =
							typeof item.sanitizeFileName === 'function' ? item.sanitizeFileName : undefined
						item.sanitizeFileName = (name: string) =>
							(prev ? prev(name) : name).replace(/\.{2,}/g, '_')
					}
				}
			},
		},
		nitro({
			preset: 'node-server',
			plugins: ['./src/server/static-response.ts'],
			hooks: {
				'vite:compile:before'(nitro) {
					const assets = nitro.options.publicAssets.find(({ baseURL }) => baseURL === '/_build/assets')
					if (assets) assets.fallthrough = true
				},
			},
			compressPublicAssets: { brotli: true, gzip: true },
			routeRules: {
				'/**': { headers: { 'strict-transport-security': 'max-age=63072000; includeSubDomains; preload' } },
				'/_build/assets/**': { headers: { 'cache-control': 'private, no-store' } },
				'/sw.js': { headers: { 'cache-control': 'no-cache, no-store, must-revalidate' } },
			},
		}),
	],
})
