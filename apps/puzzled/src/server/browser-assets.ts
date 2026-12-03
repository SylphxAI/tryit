export const ASSET_ORIGIN = 'https://api.sylphx.com'
export const ASSET_ENV = 'env_fs01jp34p38ahpzfskjywcp271j5gq'
export const ASSET_BUCKET = 'web-static'
export const ASSET_KEY_PREFIX = 'solid/'
export const ASSET_PATH_PREFIX = '/_build/assets/'
export const RETENTION_RECEIPT = 'retained-browser-assets.json'
export const BUILD_ASSET_PATH =
	/^\/_build\/assets\/(?!.*\.\.)[a-zA-Z0-9_.-]+-[a-zA-Z0-9_-]{8,}\.(?:js|css|woff2|txt)$/
export const IMMUTABLE = 'public, max-age=31536000, immutable'

export const ASSET_TYPES = {
	js: 'text/javascript; charset=utf-8',
	css: 'text/css; charset=utf-8',
	woff2: 'font/woff2',
	txt: 'text/plain; charset=utf-8',
} as const

export function assetContentType(path: string) {
	return ASSET_TYPES[path.split('.').pop() as keyof typeof ASSET_TYPES]
}

export function publicAssetUrl(path: string) {
	return (
		ASSET_ORIGIN +
		'/v1/public/objects/' +
		ASSET_ENV +
		'/' +
		ASSET_BUCKET +
		'/' +
		ASSET_KEY_PREFIX +
		path.slice(ASSET_PATH_PREFIX.length)
	)
}
