/** @jsxImportSource solid-js */
import { Play } from 'lucide-solid'
import { type Accessor, Show, Suspense } from 'solid-js'
import { DAILY_FREE_PICKS } from '@/features/daily/lib/daily-picks'
import { needsEnglishWordNotice } from '@/features/daily/lib/english-word-puzzles'
import { todayPlayPath, todayResultPath } from '@/features/daily/lib/today-play-path'
import type { HomeDayCopy } from '@/features/home/lib/home-day-copy'
import { homeParticipationCopy } from '@/features/home/lib/home-participation-copy'
import { gameFamilyColor, getGameColors } from '@/games/theme-colors'
import type { Translate } from '@/lib/i18n/translate'
import { ProgressRing } from '@/shared/solid/progress-ring'
import type { HomeDocument, HomeFacts } from './home-data'

export function HomeDayLead(props: {
	page: HomeDocument
	facts: Accessor<HomeFacts | undefined>
	t: Translate
	href: (path: string) => string
	format: Intl.NumberFormat
	copy: Accessor<HomeDayCopy>
	unread: boolean
	completedCount: number
}) {
	const { page, t, href, copy, format } = props
	const count = page.catalog.length
	const five = page.catalog.find(({ slug }) => slug === 'word-guess')
	const fastPick = () => (
		<Show
			when={five && page.featured.slug !== five.slug && !props.facts()?.hasIdentity ? five : null}
		>
			{(game) => (
				<a
					class="chrome-control flex min-h-12 w-full flex-wrap gap-x-2 rounded-xl border border-border bg-card px-3 text-center text-sm font-semibold"
					href={href(todayPlayPath(game().slug))}
				>
					{t('home.day.playToday', { game: game().name })}
					<span class="text-muted-foreground">· {game().duration}</span>
				</a>
			)}
		</Show>
	)
	const fiveNotice =
		page.featured.slug === 'word-guess' && needsEnglishWordNotice(page.locale, page.featured.slug)
	const headline = (key: HomeDayCopy['headlineKey']) => (
		<div>
			<h1 class="editorial-title max-w-xl">
				{t(`home.day.${key}`, {
					game: page.featured.name,
					count,
					picks: DAILY_FREE_PICKS,
					days: key === 'titleMemberStreak' ? (props.facts()?.streak?.currentStreak ?? 0) : 0,
				})}
			</h1>
			<Show when={key === 'guestTitle'}>
				<p class="mt-1 text-sm text-muted-foreground sm:text-base">
					{t('home.day.guestDetail', { count })}
				</p>
			</Show>
		</div>
	)
	const featuredCard = (cta: Accessor<'play' | 'result'>) => (
		<div
			data-day-puzzle-card=""
			class="home-featured-card editorial-surface grid grid-cols-[6.5rem_minmax(0,1fr)] overflow-hidden rounded-3xl sm:block"
			classList={{ [gameFamilyColor[page.featured.category]]: true }}
		>
			<div
				class="home-featured-art family-field relative flex items-center justify-center border-e border-hairline sm:border-e-0 sm:border-b"
				aria-hidden="true"
				style={{ '--game-paper': getGameColors(page.featured.theme).hex }}
			>
				<img
					src={`/motifs/${page.featured.slug}.svg`}
					alt=""
					width="160"
					height="100"
					class="home-featured-motif block h-full w-full object-contain"
				/>
				<span class="numeral absolute right-3 top-3 hidden rounded-full bg-card px-2 py-0.5 text-xs font-semibold text-muted-foreground sm:block">
					#{format.format(page.puzzleNumber)}
				</span>
			</div>
			<div class="home-featured-content p-3 sm:p-5">
				<p class="home-featured-kicker w-fit rounded-md bg-accent px-2 py-1 text-xs font-bold text-foreground">
					{t('home.lineup.freeToday')}
				</p>
				<div class="flex items-baseline justify-between gap-3">
					<p class="home-featured-title font-display text-[1.5rem] leading-tight font-extrabold sm:text-[2rem]">
						{page.featured.name}
					</p>
					<Show when={page.featured.duration}>
						<span class="numeral hidden shrink-0 text-sm text-muted-foreground sm:inline">
							{page.featured.duration}
						</span>
					</Show>
				</div>
				<Show
					when={fiveNotice}
					fallback={
						<p class="mt-0.5 line-clamp-1 text-[14px] text-muted-foreground sm:text-[15px]">
							{page.featured.tagline}
						</p>
					}
				>
					<p class="mt-0.5 text-sm font-semibold text-muted-foreground">
						{t('daily.englishWordPuzzle')}
					</p>
				</Show>
				<a
					data-day-primary-action=""
					data-home-featured={page.featured.slug}
					class="chrome-control chrome-primary mt-2 flex min-h-12 w-full px-4 py-2 text-[15px] font-bold sm:mt-4 sm:text-[16px]"
					href={href(
						cta() === 'result'
							? todayResultPath(page.featured.slug)
							: todayPlayPath(page.featured.slug),
					)}
				>
					{/* Wrap, never clip: the game name and "today" both stay readable on a
					    phone. CJK breaks at the title brackets, not inside a word. The
					    icon sits inline so it stays beside the first line however the
					    label wraps. */}
					<span class="min-w-0 text-balance text-center break-keep wrap-anywhere">
						<Play
							size={16}
							fill="currentColor"
							class="me-2 inline-block align-[-0.15em]"
							aria-hidden="true"
						/>
						{cta() === 'result'
							? t('gameResult.seeResult')
							: t('home.day.playToday', { game: page.featured.name })}
					</span>
				</a>
			</div>
		</div>
	)
	const lead = () => (
		<div class="home-day-lead min-w-0 space-y-2 sm:space-y-4">
			{headline(copy().headlineKey)}
			{featuredCard(() => copy().cta)}
			{fastPick()}
			<Show when={props.facts()?.hasIdentity && props.unread}>
				<div class="text-sm text-muted-foreground" role="status">
					<p>{t('home.hero.progressUnverified')}</p>
					<button
						type="button"
						class="chrome-control min-h-11 underline"
						onClick={() => window.location.reload()}
					>
						{t('home.hero.retryProgress')}
					</button>
				</div>
			</Show>
			<Show when={props.facts()?.hasIdentity && !props.unread}>
				<ProgressRing
					value={props.completedCount}
					max={count}
					size={72}
					title={t('home.hero.progressRingLabel', {
						done: props.completedCount,
						total: count,
					})}
				/>
			</Show>
			<Show when={homeParticipationCopy(t, props.facts()?.playerCount)}>
				{(message) => <p class="text-sm text-muted-foreground">{message()}</p>}
			</Show>
		</div>
	)
	return (
		<Suspense
			fallback={
				<div class="home-day-lead min-w-0 space-y-2 sm:space-y-4">
					{headline('guestTitle')}
					{featuredCard(() => 'play')}
					{fastPick()}
				</div>
			}
		>
			{lead()}
		</Suspense>
	)
}
