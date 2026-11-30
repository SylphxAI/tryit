import { ARCHIVE_WINDOW_DAYS } from '@/features/daily/lib/archive-days'
import { DAILY_FREE_PICKS } from '@/features/daily/lib/daily-picks'
import { FAMILY_SEATS, listPrice } from '@/features/marketing/components/catalogue-prices'
import { COMPARISON_HUB, COMPARISONS } from '@/features/marketing/components/comparison-specs'
import { USE_CASE_SPECS } from '@/features/marketing/components/use-case-specs'
import { getAllGameMetadata } from '@/games/registry'
import { CONTACT_EMAIL } from '@/lib/config/app'
import { gamePath } from '@/lib/game-slug'
import { localeFacts, locales } from '@/lib/i18n/config'
import { localizedPath } from '@/lib/seo/urls'
import { PRODUCTION_SITE_ORIGIN as SITE } from '@/lib/site-origin'

// Keep discovery in step with the same registry that supplies the game catalogue,
// and with the price catalogue that checkout charges.
const allGames = getAllGameMetadata()
const games = allGames
	.map(
		(game) =>
			`- [${game.name}](${SITE}${gamePath(game.slug)}): ${game.description.replace(/\.$/, '')}.`,
	)
	.join('\n')
const total = allGames.length
const localeLabels = localeFacts('english')
const localizedLinks = locales
	.map((locale) => {
		const link = (label: string, path: string) =>
			`[${label}](${SITE}${localizedPath(locale, path)})`
		return `- ${localeLabels[locale]} (${locale}): ${link('Home', '/')}, ${link('Games', '/games')}, ${link('Pricing', '/pricing')}, ${link('Comparisons', COMPARISON_HUB.path)}.`
	})
	.join('\n')
const comparisons = [
	`- [All comparisons](${SITE}${COMPARISON_HUB.path}): ${COMPARISON_HUB.metaDescription}`,
	...COMPARISONS.map(
		(spec) => `- [Tryit vs ${spec.rival}](${SITE}${spec.path}): ${spec.llmsSummary}`,
	),
].join('\n')
// Use cases come from their spec registry, so a new page cannot miss discovery.
const useCases = Object.values(USE_CASE_SPECS)
	.map((spec) => `- [${spec.metaTitle}](${SITE}${spec.path}): ${spec.llmsSummary}`)
	.join('\n')
const usd = {
	pass: listPrice('puzzled_starter_unlock'),
	month: listPrice('plus_individual_monthly'),
	year: listPrice('plus_individual_yearly'),
	familyMonth: listPrice('plus_family_monthly'),
	familyYear: listPrice('plus_family_yearly'),
}
const gbp = {
	pass: listPrice('puzzled_starter_unlock', 'gbp'),
	month: listPrice('plus_individual_monthly', 'gbp'),
	year: listPrice('plus_individual_yearly', 'gbp'),
	familyMonth: listPrice('plus_family_monthly', 'gbp'),
	familyYear: listPrice('plus_family_yearly', 'gbp'),
}

const document = `# Tryit

> Tryit is a daily set of ${total} word, logic, number and spatial puzzles, published by Sylphx Limited.

Pick any ${DAILY_FREE_PICKS} of today's ${total} games to play free every day, no account needed. A game you pick stays open all day.
New puzzles arrive at 16:00 UTC, with the same daily set for everyone.
Results can be shared without revealing the solution. An account keeps server-verified streaks, results and stats across devices.
No ads are shown on a puzzle while it is being played.

Tryit Plus (${usd.month}/mo or ${usd.year}/yr USD; ${gbp.month}/mo or ${gbp.year}/yr GBP) unlocks all ${total} games, puzzles from the past ${ARCHIVE_WINDOW_DAYS} days, and ad-free play everywhere.
Tryit Family extends those benefits to up to ${FAMILY_SEATS} accounts (${usd.familyMonth}/mo or ${usd.familyYear}/yr USD; ${gbp.familyMonth}/mo or ${gbp.familyYear}/yr GBP).
A one-time 3-Day Pass (${usd.pass} USD / ${gbp.pass} GBP) opens every game and the archive for 3 days, with no renewal.
Listed prices are for the US and UK; see the pricing page for other currencies.
US and Canadian prices are plus applicable tax. UK, EU, Australian, New Zealand and Japanese consumer prices include tax. Hong Kong has no VAT or GST.

## Play
- [Home](${SITE}/): Today's lineup; pick any ${DAILY_FREE_PICKS} games to play free.
- [All games](${SITE}/games): Browse the ${total}-game puzzle catalogue.
- [Archive](${SITE}/archive): Browse the past ${ARCHIVE_WINDOW_DAYS} days; playing past puzzles requires Plus access.
- [Pricing & Tryit Plus](${SITE}/pricing): Individual, Family (${FAMILY_SEATS} seats), and 3-Day Pass plans.
${games}

## Languages and regions
${localizedLinks}

## Use Cases
${useCases}

## Comparisons
${comparisons}

## Help and policies
- [Support](${SITE}/support): Product help and contact information.
- [Privacy policy](${SITE}/privacy): Data use and privacy rights.
- [Terms of service](${SITE}/terms): Terms for using Tryit.

Contact: ${CONTACT_EMAIL}.
`

export function GET() {
	return new Response(document, {
		headers: {
			'Content-Type': 'text/plain; charset=utf-8',
			// Revalidate because this document advertises the current checkout offer.
			'Cache-Control': 'public, max-age=0, must-revalidate',
		},
	})
}
