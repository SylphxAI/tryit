import { robotsDisallowPaths } from '@/lib/seo/routes'
import { isIndexableHost, PRODUCTION_SITE_ORIGIN } from '@/lib/site-origin'

/** The production crawl rules use the same route table as the sitemap. */
export function GET({ request }: { request: Request }): Response {
	const indexable = isIndexableHost(new URL(request.url).hostname)
	const document = indexable
		? [
				'User-Agent: *',
				'Allow: /',
				...robotsDisallowPaths().map((path) => `Disallow: ${path}`),
				'',
				`Sitemap: ${PRODUCTION_SITE_ORIGIN}/sitemap.xml`,
				'',
			].join('\n')
		: 'User-agent: *\nDisallow: /\n'
	return new Response(document, {
		headers: {
			'Content-Type': 'text/plain; charset=utf-8',
			'Cache-Control': 'public, max-age=0, must-revalidate',
		},
	})
}
