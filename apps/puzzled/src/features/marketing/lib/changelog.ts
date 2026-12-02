import { APP_NAME } from '@/lib/config/app'
import type { Locale } from '@/lib/i18n/config'
import type { Translate } from '@/lib/i18n/translate'
import { PRODUCTION_SITE_ORIGIN } from '@/lib/site-origin'

import { CHANGELOG_PATH } from '../changelog-path'

// Newest first. The dates describe the shipped web changes, not page views or builds.
const releases = [
	{ id: 'daily-progress', date: '2026-11-30' },
	{ id: 'board-controls', date: '2026-11-28' },
	{ id: 'share-results', date: '2026-11-27' },
] as const

export function changelogNotes(locale: Locale, translate: Translate) {
	const date = new Intl.DateTimeFormat(locale, { dateStyle: 'long', timeZone: 'UTC' })
	const t = (field: 'title' | 'intro' | 'gamesLink' | 'craftLabel') =>
		translate(`changelog.${field}`)
	return {
		title: t('title'),
		intro: t('intro'),
		gamesLink: t('gamesLink'),
		craftLabel: t('craftLabel'),
		releases: releases.map((release) => ({
			...release,
			title: translate(`changelog.releases.${release.id}.title`),
			improvement: translate(`changelog.releases.${release.id}.improvement`),
			craft: translate(`changelog.releases.${release.id}.craft`),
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
