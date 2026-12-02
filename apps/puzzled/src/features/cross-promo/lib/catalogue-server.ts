import { CATALOGUE_URL, fallbackApps, filterCatalogue } from './catalogue'

export async function catalogueResponse(
	fetchCatalogue: (url: string, init: RequestInit) => Promise<Response> = fetch,
): Promise<Response> {
	try {
		// The publisher does not serve CORS headers. Read the one public feed here;
		// never forward request headers, cookies, or follow upstream redirects.
		const response = await fetchCatalogue(CATALOGUE_URL, {
			credentials: 'omit',
			redirect: 'error',
			signal: AbortSignal.timeout(1500),
		})
		if (response.ok) {
			const entries: unknown = await response.json()
			if (Array.isArray(entries)) {
				return Response.json(filterCatalogue(entries), {
					headers: { 'cache-control': 'public, max-age=300, s-maxage=900' },
				})
			}
		}
	} catch {
		// This optional discovery surface must never block playing a puzzle.
	}
	return Response.json(fallbackApps, { headers: { 'cache-control': 'no-store' } })
}
