import { gamePath, PLAYER_TITLE } from '@/lib/game-slug'
import { withVisitAnalyticsConsent } from './consent'
import { sendGa4Event } from './google-tag'

/** Custom GA4 funnel event, not an Ads conversion or GA4 key event. */
export function trackGa4GameStart(
	slug: string,
	mode: 'daily' | 'archive',
): (() => void) | undefined {
	if (typeof window === 'undefined' || !Object.hasOwn(PLAYER_TITLE, slug)) return
	const send = () => {
		// Don't inherit the tag's first page view context, which can contain click IDs.
		sendGa4Event('game_start', {
			game_slug: slug,
			mode,
			page_location: `${window.location.origin}${gamePath(slug)}`,
			page_referrer: '',
		})
	}
	return withVisitAnalyticsConsent(send)
}
