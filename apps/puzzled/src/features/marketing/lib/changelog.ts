import { APP_NAME } from '@/lib/config/app'
import type { Locale } from '@/lib/i18n/config'
import { PRODUCTION_SITE_ORIGIN } from '@/lib/site-origin'

import { CHANGELOG_PATH } from '../changelog-path'

// Newest first. The dates describe the shipped web changes, not page views or builds.
const releases = [
	{ id: 'daily-progress', date: '2026-11-30' },
	{ id: 'board-controls', date: '2026-11-28' },
	{ id: 'share-results', date: '2026-11-27' },
] as const

type ReleaseId = (typeof releases)[number]['id']
type ChangelogCopy = {
	title: string
	intro: string
	gamesLink: string
	craftLabel: string
	releases: Record<ReleaseId, { title: string; improvement: string; craft: string }>
}

// Keep release copy in the route's server data, out of shared player bundles.
const loadCopy = {
	'en-US': () => import('@/messages/en-US/changelog.json'),
	'zh-HK': () => import('@/messages/zh-HK/changelog.json'),
	'zh-TW': () => import('@/messages/zh-TW/changelog.json'),
	'zh-CN': () => import('@/messages/zh-CN/changelog.json'),
	ja: () => import('@/messages/ja/changelog.json'),
	es: () => import('@/messages/es/changelog.json'),
	'pt-BR': () => import('@/messages/pt-BR/changelog.json'),
} satisfies Record<Exclude<Locale, 'en-GB'>, () => Promise<{ default: ChangelogCopy }>>

export async function readChangelog(locale: Locale) {
	const { default: copy } = await loadCopy[locale === 'en-GB' ? 'en-US' : locale]()
	const date = new Intl.DateTimeFormat(locale, { dateStyle: 'long', timeZone: 'UTC' })
	return {
		title: copy.title,
		intro: copy.intro,
		gamesLink: copy.gamesLink,
		craftLabel: copy.craftLabel,
		releases: releases.map((release) => ({
			...release,
			...copy.releases[release.id],
			dateLabel: date.format(new Date(release.date)),
		})),
	}
}

export const changelogApplication = {
	'@context': 'https://schema.org',
	'@type': 'SoftwareApplication',
	name: APP_NAME,
	url: PRODUCTION_SITE_ORIGIN,
	applicationCategory: 'GameApplication',
	operatingSystem: 'Any',
	releaseNotes: PRODUCTION_SITE_ORIGIN + CHANGELOG_PATH,
	dateModified: releases[0].date,
} as const
