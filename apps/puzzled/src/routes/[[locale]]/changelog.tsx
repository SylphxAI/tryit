/** @jsxImportSource solid-js */
import { createAsync, query, type RouteDefinition, useParams } from '@solidjs/router'
import { Show } from 'solid-js'
import { getRequestEvent } from 'solid-js/web'
import { ReleaseNotes } from '@/features/marketing/changelog/release-notes'
import { CHANGELOG_PATH } from '@/features/marketing/changelog-path'
import { defaultLocale, isValidLocale } from '@/lib/i18n/config'
import { createTranslator } from '@/lib/i18n/translate'
import { pageMetadata } from '@/lib/seo/page-metadata'
import { localizedPath } from '@/lib/seo/urls'
import { JsonLd } from '@/shared/solid/json-ld'
import { PageMeta } from '@/shared/solid/page-meta'
import { SiteShell } from '@/shared/solid/site-shell'
import { siteShellData } from '@/shared/solid/site-shell-data'

const readPage = query(async (localeParam: string) => {
	'use server'
	const event = getRequestEvent()
	if (!event) throw new Error('Changelog needs a request')
	const { request } = event
	event.response.headers.set('Cache-Control', 'private, no-store')
	const [{ changelogApplication, changelogNotes }, { canonicalSiteOrigin }, { readSignedIn }] =
		await Promise.all([
			import('@/features/marketing/lib/changelog'),
			import('@/lib/site-origin-request'),
			import('@/lib/identity/signed-in'),
		])
	const locale = isValidLocale(localeParam) ? localeParam : defaultLocale
	const t = createTranslator(locale)
	const notes = changelogNotes(locale, t)
	return {
		notes,
		signedIn: await readSignedIn(request),
		application: changelogApplication,
		gamesHref: localizedPath(locale, '/games'),
		shell: siteShellData(locale, CHANGELOG_PATH, t, new Date()),
		meta: pageMetadata({
			locale,
			path: CHANGELOG_PATH,
			title: notes.title,
			description: notes.intro,
			baseUrl: canonicalSiteOrigin(request.headers),
		}),
	}
}, 'changelog-page')

export const route = {
	matchFilters: { locale: isValidLocale },
	preload: ({ params }) => readPage(params.locale ?? defaultLocale),
} satisfies RouteDefinition

export default function Changelog() {
	const params = useParams()
	const page = createAsync(() => readPage(params.locale ?? defaultLocale), { deferStream: true })
	return (
		<Show when={page()} keyed>
			{(data) => (
				<SiteShell data={data.shell} signedIn={data.signedIn}>
					<PageMeta value={data.meta} />
					<JsonLd value={data.application} />
					<main id="main-content" tabIndex={-1} class="flex-1">
						<ReleaseNotes notes={data.notes} gamesHref={data.gamesHref} />
					</main>
				</SiteShell>
			)}
		</Show>
	)
}
