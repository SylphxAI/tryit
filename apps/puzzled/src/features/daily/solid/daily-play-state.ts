import { ConnectError } from '@connectrpc/connect'
import { createEffect, createResource, createSignal, onCleanup, onMount } from 'solid-js'
import { withVisitAnalyticsConsent } from '@/features/analytics/lib/consent'
import { sendFunnel } from '@/features/analytics/lib/funnel'
import { trackCoreAction } from '@/features/analytics/lib/signal-stages'
import type { GamePageData } from '@/features/catalog/solid/game-data'
import type { PuzzleDifficulty } from '@/games/types'
import { isPlusRequiredError } from '@/lib/billing/plus'
import { getTodayProgress, startDaily } from '@/lib/connect/puzzle-client'
import { withPresentationDeadline } from '@/lib/presentation-document'
import { classifyDailyResponse, type DailySnapshot, loadDailySnapshot } from '../lib/daily-fallback'
import { claimedDailyPicks } from '../lib/daily-picks'
import { rememberDailyLevel } from '../lib/daily-resume-path'
import type { GameDayRequest } from '../lib/day-request'
import { readPlayGuestStatus } from './play-analytics-context'
import { readPlayDraftScope } from './play-scope'

type Playable = Extract<DailySnapshot, { kind: 'playable' }> & { draftScope?: string | null }
type State = Exclude<DailySnapshot, { kind: 'playable' }> | Playable | { kind: 'locked' }

async function withDraftScope(snapshot: State, archive: boolean): Promise<State> {
	if (archive || snapshot.kind !== 'playable' || !snapshot.puzzleId) return snapshot
	const draftScope = await readPlayDraftScope()
	return { ...snapshot, draftScope: draftScope ?? null }
}

const failed = (error: unknown): State =>
	isPlusRequiredError(ConnectError.from(error).rawMessage)
		? { kind: 'locked' }
		: { kind: 'unavailable' }

export type DailyPlayProps = {
	data: GamePageData
	day: GameDayRequest
	todayKey: string
	resetAt: number
	onLandingBlocked: () => void
	chooseDifficulty: boolean
	onPlayable: (slug: string, mode: 'daily' | 'archive') => void
	difficulty?: PuzzleDifficulty
	started: boolean
	initial?: State
}

export function createDailyPlayState(
	props: DailyPlayProps,
	{
		slug,
		archive,
		choose,
		hasBoard,
	}: { slug: string; archive: boolean; choose: boolean; hasBoard: boolean },
) {
	const [starting, setStarting] = createSignal(false)
	const [entered, setEntered] = createSignal(false)
	const autoStart = props.started && !archive && !choose && hasBoard
	const input = { gameSlug: slug, difficulty: props.difficulty, puzzleDate: props.day.puzzleDate }
	const [mounted, setMounted] = createSignal(false)
	let disposed = false
	let stopStartSignal: (() => void) | undefined
	onCleanup(() => {
		disposed = true
		stopStartSignal?.()
	})
	const openDaily = async (puzzleDate: string) => {
		const { daily, signalGuestStart } = await startDaily({ ...input, puzzleDate })
		const next = classifyDailyResponse(daily)
		if (next.kind === 'playable' && !archive && signalGuestStart && !disposed) {
			stopStartSignal?.()
			stopStartSignal = withVisitAnalyticsConsent(() => {
				trackCoreAction(slug, 'start')
			})
		}
		return next.kind === 'startable' ? { kind: 'unavailable' as const } : next
	}
	const [state, { mutate, refetch }] = createResource(
		mounted,
		async (_, { refetching }): Promise<State> => {
			// Keep the SSR snapshot on hydration; only a fallback or explicit retry reads again.
			if (!refetching && props.initial) return withDraftScope(props.initial, archive)
			try {
				// Read first: a reload of an already picked board must not StartDaily again.
				const snapshot = await loadDailySnapshot(input)
				const next =
					autoStart && snapshot.kind === 'startable'
						? await openDaily(snapshot.puzzleDate)
						: snapshot
				return await withDraftScope(next, archive)
			} catch (error) {
				return failed(error)
			}
		},
		{ initialValue: props.initial, ssrLoadFrom: 'initial' },
	)
	onMount(() => setMounted(true))
	const [isGuest, { refetch: retryGuestStatus }] = createResource(mounted, () =>
		withPresentationDeadline(readPlayGuestStatus(), undefined),
	)
	const play = async (puzzleDate: string) => {
		if (starting() || !hasBoard) return
		setStarting(true)
		try {
			const next = await withDraftScope(await openDaily(puzzleDate), archive)
			if (next.kind === 'playable') setEntered(true)
			mutate(next)
		} catch (error) {
			mutate(failed(error))
		} finally {
			setStarting(false)
		}
	}
	const snapshot = <K extends State['kind']>(kind: K) => {
		const value = state.latest
		// Do not mount editable real boards until the scope read has settled.
		if (!archive && value?.kind === 'playable' && value.puzzleId && value.draftScope === undefined)
			return undefined
		return value?.kind === kind ? (value as Extract<State, { kind: K }>) : undefined
	}
	let seen = false
	createEffect(() => {
		const value = snapshot('playable')
		if (!value || seen || !hasBoard || choose) return
		seen = true
		sendFunnel({ event: 'game_start', game_slug: slug })
		if (!archive) rememberDailyLevel(value.puzzleDate, slug, props.difficulty)
		props.onPlayable(slug, archive ? 'archive' : 'daily')
	})
	createEffect(() => {
		if (snapshot('locked') || (choose && (snapshot('closed') || snapshot('completed'))))
			props.onLandingBlocked()
	})
	const [claimedPicks, { refetch: retryPicks }] = createResource(
		() => mounted() && !archive && snapshot('playable')?.puzzleDate,
		async (dayKey) => {
			try {
				const claimed = claimedDailyPicks(await getTodayProgress([]), dayKey)
				return { picks: claimed?.includes(slug) ? claimed : null }
			} catch {
				return { failed: true as const }
			}
		},
		{ initialValue: null },
	)
	const pickIndex = () => (claimedPicks.latest?.picks?.indexOf(slug) ?? -1) + 1
	return {
		state,
		refetch,
		isGuest,
		retryGuestStatus,
		starting,
		entered,
		play,
		snapshot,
		claimedPicks,
		retryPicks,
		pickIndex,
	}
}
