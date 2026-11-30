/** Canonical routes for the English-only puzzle guides, without their article content. */
export const USE_CASE_SLUGS = [
	'daily-word-and-logic-puzzles-online',
	'family-brain-games-no-ads',
	'quick-brain-break-no-sign-up',
] as const

export type UseCaseSlug = (typeof USE_CASE_SLUGS)[number]

export function useCasePath(slug: UseCaseSlug): `/use-cases/${UseCaseSlug}` {
	return `/use-cases/${slug}`
}
