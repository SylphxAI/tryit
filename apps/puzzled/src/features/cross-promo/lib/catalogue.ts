export const CATALOGUE_URL = 'https://sylphx.com/apps/index.json'

const liveApps = {
	luzzy: { name: 'Luzzy', origin: 'https://luzzy.chat' },
	pixzy: { name: 'Pixzy', origin: 'https://pixzy.ai' },
	karozy: { name: 'Karozy', origin: 'https://karozy.ai' },
	viszy: { name: 'Viszy', origin: 'https://viszy.ai' },
	tachyn: { name: 'Tachyn', origin: 'https://tachyn.ai' },
}

const excluded =
	/(?:^|-)(?:tryit|spiron|mark|epiow|ozyrix|staging|stage|preview|test|dev|sandbox|qa)(?:-|$)/

export type CrossPromoApp = { slug: string; name: string; href: string }

export function crossPromoHref(origin: string): string {
	return (
		origin +
		'/?' +
		new URLSearchParams({
			utm_source: 'tryit',
			utm_medium: 'cross_promo',
			utm_campaign: 'sylphx_mesh',
		})
	)
}

export const fallbackApps: readonly CrossPromoApp[] = Object.entries(liveApps).map(
	([slug, { name, origin }]) => ({ slug, name, href: crossPromoHref(origin) }),
)

export function filterCatalogue(entries: unknown[]): CrossPromoApp[] {
	const apps = new Map<string, CrossPromoApp>()
	for (const entry of entries) {
		if (!entry || typeof entry !== 'object') continue
		const { slug, name, url, crossPromo } = entry as Record<string, unknown>
		if (
			typeof slug !== 'string' ||
			slug.length > 48 ||
			!/^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/.test(slug) ||
			excluded.test(slug) ||
			apps.has(slug) ||
			typeof name !== 'string' ||
			!name.trim() ||
			name.trim().length > 40 ||
			typeof url !== 'string'
		)
			continue
		const destination = URL.parse(url)
		if (
			destination?.protocol !== 'https:' ||
			destination.username ||
			destination.password ||
			destination.port ||
			destination.pathname !== '/'
		)
			continue

		// The hub currently mixes consumer and developer apps without an eligibility field.
		// Only the known live origins qualify unmarked. New apps can opt in at the
		// publisher with crossPromo: true and a slug-matched production domain.
		if (Object.hasOwn(liveApps, slug)) {
			if (
				destination.origin !== liveApps[slug as keyof typeof liveApps].origin ||
				crossPromo === false
			)
				continue
		} else if (
			crossPromo !== true ||
			!destination.hostname.startsWith(`${slug}.`) ||
			!/^[a-z]{2,}$/.test(destination.hostname.slice(slug.length + 1))
		)
			continue

		apps.set(slug, { slug, name: name.trim(), href: crossPromoHref(destination.origin) })
	}
	return [...apps.values()]
}

/** Fetch only the public catalogue; an intentional empty list is not an outage. */
export async function fetchCatalogue(
	read: (url: string, init: RequestInit) => Promise<Response> = fetch,
): Promise<readonly CrossPromoApp[]> {
	try {
		const response = await read(CATALOGUE_URL, {
			credentials: 'omit',
			redirect: 'error',
			referrerPolicy: 'no-referrer',
			signal: AbortSignal.timeout(2500),
		})
		if (response.ok) {
			const entries: unknown = await response.json()
			if (Array.isArray(entries)) return filterCatalogue(entries)
		}
	} catch {
		// Network and CORS errors must not affect puzzle play.
	}
	return fallbackApps
}
