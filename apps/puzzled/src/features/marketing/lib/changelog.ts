import { APP_NAME } from '@/lib/config/app'
import type { Locale } from '@/lib/i18n/config'
import type { Translate } from '@/lib/i18n/translate'
import { localizedPath } from '@/lib/seo/urls'
import { PRODUCTION_SITE_ORIGIN } from '@/lib/site-origin'
import { CHANGELOG_PATH } from '../changelog-path'

// Ship dates for the web experience, newest first.
const releases = [
	{ key: 'daily-progress', date: '2026-11-30', artwork: 'straight-to-board', path: '/' },
	{ key: 'board-controls', date: '2026-11-28', artwork: 'cage-sudoku', path: '/games' },
	{ key: 'share-results', date: '2026-11-27', artwork: 'share-result', path: '/' },
] as const

export function changelogNotes(locale: Locale, translate: Translate) {
	const date = new Intl.DateTimeFormat(locale, { dateStyle: 'long', timeZone: 'UTC' })
	return {
		title: translate('footer.changelog'),
		intro: translate('changelog.intro'),
		gamesLink: translate('changelog.gamesLink'),
		timeline: translate('changelog.timeline'),
		releases: releases.map(({ key, date: day, artwork, path }) => {
			const text = (field: 'title' | 'lead' | 'detail' | 'alt') =>
				translate(`changelog.releases.${key}.${field}`)
			return {
				date: day,
				dateLabel: date.format(new Date(day)),
				title: text('title'),
				paragraphs: [text('lead'), text('detail')],
				hero: { src: `/changelog/tryit-${day}-${artwork}.webp`, alt: text('alt') },
				cta: {
					href: localizedPath(locale, path),
					label: translate(path === '/' ? 'changelog.playToday' : 'catalog.gamePage.relatedAll'),
				},
			}
		}),
	}
}

export type ChangelogNotes = ReturnType<typeof changelogNotes>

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
