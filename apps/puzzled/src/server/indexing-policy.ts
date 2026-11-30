import { definePlugin } from 'nitro'
import { isIndexableHost } from '@/lib/site-origin'

export default definePlugin((nitro) => {
	// Apply after routing: documents, redirects, files and errors share one policy.
	nitro.hooks.hook('response', (response, event) => {
		if (!isIndexableHost(new URL(event.req.url).hostname)) {
			response.headers.set('X-Robots-Tag', 'noindex, nofollow')
		}
	})
})
