/** @jsxImportSource solid-js */
import { createAsync, query, type RouteDefinition, useParams } from '@solidjs/router'
import { For, Show } from 'solid-js'
import { getRequestEvent } from 'solid-js/web'
import { CHANGELOG_PATH } from '@/features/marketing/changelog-path'
import { MarketingHero } from '@/features/marketing/solid/marketing-hero'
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
	const [{ changelogApplication, readChangelog }, { canonicalSiteOrigin }, { readSignedIn }] =
		await Promise.all([
			import('@/features/marketing/lib/changelog'),
			import('@/lib/site-origin-request'),
			import('@/lib/identity/signed-in'),
		])
	const locale = isValidLocale(localeParam) ? localeParam : defaultLocale
	const [notes, signedIn] = await Promise.all([readChangelog(locale), readSignedIn(request)])
	return {
		notes,
		signedIn,
		application: changelogApplication,
		gamesHref: localizedPath(locale, '/games'),
		shell: siteShellData(locale, CHANGELOG_PATH, createTranslator(locale), new Date()),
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
						<MarketingHero
							title={data.notes.title}
							lead={data.notes.intro}
							actions={
								<a
									href={data.gamesHref}
									class="inline-flex min-h-11 items-center gap-2 font-semibold underline underline-offset-4"
								>
									{data.notes.gamesLink} <span aria-hidden="true">→</span>
								</a>
							}
						/>
						<div class="page-shell-wide pb-12 md:pb-20">
							<For each={data.notes.releases}>
								{(release) => (
									<article
										aria-labelledby={release.id}
										class="grid gap-3 border-t border-hairline py-7 md:grid-cols-[10rem_minmax(0,42rem)] md:gap-8 md:py-9"
									>
										<time
											dateTime={release.date}
											class="tnum text-sm font-medium text-muted-foreground md:pt-1.5"
										>
											{release.dateLabel}
										</time>
										<div class="min-w-0">
											<h2
												id={release.id}
												class="font-display text-2xl leading-tight text-balance md:text-3xl"
											>
												{release.title}
											</h2>
											<p class="mt-2 leading-relaxed">{release.improvement}</p>
											<div class="mt-4 rounded-r-xl border-l-2 border-accent-warm bg-surface-muted px-4 py-3 md:px-5">
												<h3 class="text-sm font-semibold">{data.notes.craftLabel}</h3>
												<p class="mt-1 text-sm leading-relaxed text-muted-foreground">
													{release.craft}
												</p>
											</div>
										</div>
									</article>
								)}
							</For>
						</div>
					</main>
				</SiteShell>
			)}
		</Show>
	)
}
