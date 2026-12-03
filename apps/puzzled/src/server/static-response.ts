import { definePlugin } from 'nitro'
import { isAnonymousGet, PRIVATE_CACHE } from '@/lib/public-document'
import { ASSET_PATH_PREFIX, BUILD_ASSET_PATH, IMMUTABLE } from './browser-assets'

export default definePlugin(({ hooks }) => {
	hooks.hook('response', (response, { req }) => {
		const { pathname: path, search } = new URL(req.url)
		if (!path.startsWith(ASSET_PATH_PREFIX)) return
		const immutable =
			BUILD_ASSET_PATH.test(path) &&
			!search &&
			isAnonymousGet(req) &&
			(response.status === 200 || response.status === 304) &&
			!response.headers.has('set-cookie')
		response.headers.set('Cache-Control', immutable ? IMMUTABLE : PRIVATE_CACHE)
	})
})
