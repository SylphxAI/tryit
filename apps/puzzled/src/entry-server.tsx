/** @jsxImportSource solid-js */
import { createHandler, StartServer } from '@solidjs/start/server'
import { getRequestEvent } from 'solid-js/web'
import displayFont from '@/app/fonts/bricolage-grotesque-latin.woff2?url'
import textFont from '@/app/fonts/figtree-latin.woff2?url'
import { defaultLocale } from '@/lib/i18n/config'
import { pageLocale } from '@/lib/i18n/page-locale'
import { documentResponse } from '@/server/document-cache'
import { retainedAssetDigest, retainedBrowserAsset } from '@/server/retained-browser-assets'
import { initialThemeScript } from '@/shared/solid/theme'

const app = createHandler(
	() => (
		<StartServer
			document={({ assets, children, scripts }) => {
				const event = getRequestEvent()
				const request = event?.request
				const nonce = event?.locals.cspNonce
				return (
					<html lang={request ? pageLocale(new URL(request.url).pathname) : defaultLocale}>
						<head>
							<meta charset="utf-8" />
							<meta
								name="viewport"
								content="width=device-width, initial-scale=1, viewport-fit=cover"
							/>
							<link
								rel="preload"
								href={displayFont}
								as="font"
								type="font/woff2"
								crossOrigin="anonymous"
							/>
							<link
								rel="preload"
								href={textFont}
								as="font"
								type="font/woff2"
								crossOrigin="anonymous"
							/>
							<link rel="manifest" href="/manifest.webmanifest" />
							<script
								nonce={typeof nonce === 'string' ? nonce : undefined}
								innerHTML={initialThemeScript}
							/>
							{assets}
						</head>
						<body>
							<div id="app">{children}</div>
							{scripts}
						</body>
					</html>
				)
			}}
		/>
	),
	({ locals }) => ({ nonce: typeof locals.cspNonce === 'string' ? locals.cspNonce : undefined }),
)

export default {
	async fetch(request: Request) {
		const startedAt = new Date()
		const digest = retainedAssetDigest()
		if (digest) {
			const asset = await retainedBrowserAsset(request)
			if (asset) return asset
		}
		return documentResponse(request, await app.fetch(request), digest, startedAt)
	},
}
