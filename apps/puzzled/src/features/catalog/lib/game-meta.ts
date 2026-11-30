import type { GameSlug } from '@/games/registry'
import { type Locale, localeGroups } from '@/lib/i18n/config'

// The broad catalog categories stay useful for filters. Where players search
// for a more specific format, use that format in the English search metadata.
const ENGLISH_PUZZLE_GENRES: Partial<Record<GameSlug, string>> = {
	'word-groups': 'word grouping',
	arithmo: 'math',
	crossword: 'mini crossword',
}

/** Add the closing full stop a module rule may lack, without doubling any. */
export function withTerminalStop(text: string, stop: string): string {
	const trimmed = text.trim()
	return /[.!?。！？]$/.test(trimmed) ? trimmed : `${trimmed}${stop}`
}

type Reader = (key: string, values?: Record<string, string>) => string

export function gameMetaGenre(t: Reader, locale: Locale, slug: GameSlug, category: string): string {
	return (
		(localeGroups.english.includes(locale) && ENGLISH_PUZZLE_GENRES[slug]) ||
		t(`gamePage.genre.${category}`)
	)
}

export function gameMetaTitle(t: Reader, game: string, genre: string): string {
	return t('gamePage.metaTitle', { game, genre })
}

export function gameMetaDescription(
	t: Reader,
	game: string,
	genre: string,
	rule: string,
	stop: string,
): string {
	return t('gamePage.metaDescription', {
		game,
		genre,
		rule: withTerminalStop(rule, stop),
	})
}
