import type { Locale } from '@/lib/i18n/config'
import { localizedPath } from '@/lib/seo/urls'

export const ARCHIVE_CHECKOUT_TRIGGER = 'archive_banner'

/** A return URL can select only a day the archive is currently showing. */
export function selectArchiveDay(days: readonly string[], requested?: string | null): string {
	return requested && days.includes(requested) ? requested : (days[0] ?? '')
}

export function archiveCheckoutPath(locale: Locale, day: string) {
	return localizedPath(locale, `/archive?${new URLSearchParams({ date: day })}`)
}
