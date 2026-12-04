/** @jsxImportSource solid-js */
import { createAsync, query, type RouteDefinition, useParams } from '@solidjs/router'
import { Show } from 'solid-js'
import { getRequestEvent } from 'solid-js/web'
import { HomePage } from '@/features/marketing/solid/home-page'
import { defaultLocale, isValidLocale } from '@/lib/i18n/config'
import { isSharedDocumentRequest, PRIVATE_CACHE } from '@/lib/public-document'
import { PRODUCTION_SITE_ORIGIN } from '@/lib/site-origin'
import { canonicalSiteOrigin } from '@/lib/site-origin-request'

const getHome = query(async (value: string) => {
	'use server'
	const event = getRequestEvent()
	if (!event) throw new Error('Home requires a request')
	const { request } = event
	const shared = isSharedDocumentRequest(request)
	// The shared representation is selected by URL, not market or visitor headers.
	const viewer = shared ? new Request(request.url) : request
	const { homeDocument, readHomeFacts } = await import('@/features/marketing/solid/home-data')
	const { lineupMotifSvg } = await import('@/features/marketing/solid/home-lineup-art')
	const page = homeDocument(
		isValidLocale(value) ? value : defaultLocale,
		shared ? PRODUCTION_SITE_ORIGIN : canonicalSiteOrigin(request.headers),
		new Date(),
		lineupMotifSvg,
		viewer.headers,
	)
	const { facts, noticeEndsAt } = await readHomeFacts(viewer, page.dayKey)
	if (!shared) {
		event.response.headers.set('Cache-Control', PRIVATE_CACHE)
	} else if (noticeEndsAt !== null) {
		event.response.headers.set('Expires', new Date(noticeEndsAt).toUTCString())
	}
	return { page, facts }
}, 'home-document')

export const route = {
	matchFilters: { locale: isValidLocale },
	preload: ({ params }) => getHome(params.locale ?? defaultLocale),
} satisfies RouteDefinition

export default function Page() {
	const params = useParams()
	// Resolve the bounded reads before rendering metadata and the daily hero.
	// Both must appear exactly once even without script-driven stream insertion.
	const home = createAsync(() => getHome(params.locale ?? defaultLocale), { deferStream: true })
	return (
		<Show when={home()} keyed>
			{({ page, facts }) => <HomePage page={page} facts={() => facts} />}
		</Show>
	)
}
