/**
 * Consented ad-optimization funnel stages on the Signal stream:
 * core_action and pricing_or_paywall_view.
 *
 * Every property is rebuilt from an allowlist, so no free-form text, player,
 * auth or customer identifier, or email can reach the payload. Delivery uses
 * the page-view gate in consent.ts: denied, EEA-unanswered and GPC send nothing.
 */
import { canonicalizeGameSlug, PLAYER_TITLE } from '@/lib/game-slug'
import { trustedEntrySurface } from './checkout-entry-surface'
import { trackSignalEvent } from './consent'

const STATUSES = ['won', 'lost'] as const

/** An allowlisted entry surface; anything unknown, absent or malformed is `other`. */
export function stageEntrySurface(value: unknown): string {
	return trustedEntrySurface(value) ?? 'other'
}

function gameSlug(value: unknown): string | undefined {
	if (typeof value !== 'string' || value.length > 64) return undefined
	const slug = canonicalizeGameSlug(value)
	return Object.hasOwn(PLAYER_TITLE, slug) ? slug : undefined
}

function oneOf<T extends string>(value: unknown, options: readonly T[]): T | undefined {
	return options.find((option) => option === value)
}

/** Call only on the corresponding committed guest outcome from the API. */
export function trackCoreAction(slug: string, outcome: 'start' | 'won' | 'lost'): boolean {
	const game_slug = gameSlug(slug)
	if (!game_slug) return false
	if (outcome === 'start')
		return trackSignalEvent('core_action', { action_kind: 'game_start', game_slug, mode: 'daily' })
	const status = oneOf(outcome, STATUSES)
	if (!status) return false
	return trackSignalEvent('core_action', {
		action_kind: 'game_finish',
		game_slug,
		mode: 'daily',
		status,
	})
}

const viewedSurfaces = new Set<string>()

/** One pricing or paywall exposure per surface per page load. */
export function trackPricingOrPaywallView(surface: unknown): boolean {
	const entry_surface = stageEntrySurface(surface)
	if (viewedSurfaces.has(entry_surface)) return false
	const sent = trackSignalEvent('pricing_or_paywall_view', { entry_surface })
	if (sent) viewedSurfaces.add(entry_surface)
	return sent
}

export function resetPricingOrPaywallViews(): void {
	viewedSurfaces.clear()
}
