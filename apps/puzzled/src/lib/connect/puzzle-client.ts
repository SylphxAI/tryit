/**
 * technology-stack-profile: generated PuzzleService client (createClient + transport).
 * Primary product play path under default Connect authority.
 */

import { create } from '@bufbuild/protobuf'
import { type Client, createClient } from '@connectrpc/connect'
import { type ShareAction, trackBehavioralEvent } from '@/features/analytics/lib/behavioral-events'
import { IDEMPOTENCY_KEY_HEADER } from '@/lib/idempotency-key'
import {
	CheckGuessRequestSchema,
	CheckPracticeGuessRequestSchema,
	GetDailyRequestSchema,
	type GetDailyResponse,
	GetPracticePuzzleRequestSchema,
	GetPuzzleRequestSchema,
	type GetPuzzleResponse,
	GetSharedResultRequestSchema,
	type GetSharedResultResponse,
	PuzzleService,
	ShareResultRequestSchema,
	StartDailyRequestSchema,
	SubmitGuessRequestSchema,
	type SubmitGuessResponse,
	SubmitPracticeRequestSchema,
} from '../../gen/connect/puzzled/v1/puzzle_pb'
import {
	encodeSubmissionJson,
	type GetDailyInput,
	type GetPuzzleInput,
	type SubmitGuessInput,
	validateGetDailyInput,
	validateGetPuzzleInput,
	validateSubmitGuessInput,
} from './puzzle-domain'
import { readTodayProgress } from './today-progress'
import { ensureGuestSession, getConnectTransport } from './transport'

export type PuzzleServiceClient = Client<typeof PuzzleService>

export const puzzleQueryKeys = {
	root: ['puzzled', 'v1', 'PuzzleService'] as const,
	getPuzzle: (input: GetPuzzleInput) =>
		[
			...puzzleQueryKeys.root,
			'GetPuzzle',
			input.gameSlug,
			input.seed,
			input.difficulty ?? 'medium',
		] as const,
	getDaily: (input: GetDailyInput) =>
		[
			...puzzleQueryKeys.root,
			'GetDaily',
			input.gameSlug,
			input.difficulty ?? null,
			input.puzzleId ?? null,
		] as const,
}

export function createPuzzleServiceClient(baseUrl?: string): PuzzleServiceClient {
	return createClient(PuzzleService, getConnectTransport(baseUrl))
}

export async function getPuzzle(
	input: GetPuzzleInput,
	client?: PuzzleServiceClient,
): Promise<GetPuzzleResponse> {
	const err = validateGetPuzzleInput(input)
	if (err) throw new Error(err)
	const c = client ?? createPuzzleServiceClient()
	return c.getPuzzle(
		create(GetPuzzleRequestSchema, {
			gameSlug: input.gameSlug.trim(),
			seed: BigInt(Math.trunc(input.seed)),
			difficulty: (input.difficulty ?? 'medium').trim(),
		}),
	)
}

export async function getDaily(
	input: GetDailyInput,
	client?: PuzzleServiceClient,
): Promise<GetDailyResponse> {
	const err = validateGetDailyInput(input)
	if (err) throw new Error(err)
	const c = client ?? createPuzzleServiceClient()
	return c.getDaily(
		create(GetDailyRequestSchema, {
			gameSlug: input.gameSlug.trim(),
			difficulty: (input.difficulty ?? '').trim(),
			puzzleId: input.puzzleId?.trim() || undefined,
			puzzleDate: input.puzzleDate?.trim() || undefined,
		}),
	)
}

export async function getTodayProgress(gameSlugs: readonly string[]) {
	const client = createPuzzleServiceClient()
	return readTodayProgress((timeoutMs) =>
		client.getTodayProgress({ gameSlugs: [...gameSlugs] }, { timeoutMs }),
	)
}

export async function submitGuess(
	input: SubmitGuessInput,
	client?: PuzzleServiceClient,
): Promise<SubmitGuessResponse> {
	const err = validateSubmitGuessInput(input)
	if (err) throw new Error(err)
	const c = client ?? createPuzzleServiceClient()
	const idempotencyKey = input.idempotencyKey?.trim()
	return c.submitGuess(
		create(SubmitGuessRequestSchema, {
			gameSlug: input.gameSlug.trim(),
			difficulty: (input.difficulty ?? 'medium').trim(),
			status: input.status,
			attempts: Math.trunc(input.attempts),
			timeSpentMs: BigInt(Math.trunc(input.timeSpentMs)),
			submissionJson: encodeSubmissionJson(input),
			puzzleId: input.puzzleId?.trim() || undefined,
			puzzleDate: input.puzzleDate?.trim() || undefined,
		}),
		idempotencyKey ? { headers: { [IDEMPOTENCY_KEY_HEADER]: idempotencyKey } } : undefined,
	)
}

/** Only an explicit play action calls this; GetDaily never commits a pick. */
export async function startDaily(input: {
	gameSlug: string
	puzzleDate: string
	difficulty?: string
}) {
	await ensureGuestSession()
	const response = await createPuzzleServiceClient().startDaily(
		create(StartDailyRequestSchema, input),
	)
	if (!response.daily) throw new Error('missing_daily_snapshot')
	return { daily: response.daily, signalGuestStart: response.signalGuestStart }
}

/**
 * Grade one in-game guess on the server (word-guess, word-groups), so the
 * client never holds the answer. The server caps graded guesses at the game's
 * own limit.
 */
export async function checkGuess(
	input: {
		gameSlug: string
		guess: unknown
		puzzleId?: string
		puzzleDate?: string
		difficulty?: string
	},
	client?: PuzzleServiceClient,
): Promise<unknown> {
	const c = client ?? createPuzzleServiceClient()
	const response = await c.checkGuess(
		create(CheckGuessRequestSchema, {
			gameSlug: input.gameSlug.trim(),
			difficulty: (input.difficulty ?? '').trim(),
			puzzleId: input.puzzleId?.trim() || undefined,
			puzzleDate: input.puzzleDate?.trim() || undefined,
			guessJson: JSON.stringify(input.guess),
		}),
	)
	return JSON.parse(response.resultJson)
}

export type PracticePuzzleInput = {
	gameSlug: string
	practiceSeed: bigint
	difficulty?: string
}

export type SubmitPracticeInput = PracticePuzzleInput &
	Pick<SubmitGuessInput, 'status' | 'attempts' | 'timeSpentMs'> & { submissionJson: string }

export function getPracticePuzzle(
	input: PracticePuzzleInput,
	client = createPuzzleServiceClient(),
) {
	return client.getPracticePuzzle(create(GetPracticePuzzleRequestSchema, input))
}

export async function checkPracticeGuess(
	{ guess, ...input }: PracticePuzzleInput & { guess: unknown },
	client = createPuzzleServiceClient(),
): Promise<unknown> {
	const { resultJson } = await client.checkPracticeGuess(
		create(CheckPracticeGuessRequestSchema, { ...input, guessJson: JSON.stringify(guess) }),
	)
	return JSON.parse(resultJson)
}

export function submitPractice(input: SubmitPracticeInput, client = createPuzzleServiceClient()) {
	return client.submitPractice(
		create(SubmitPracticeRequestSchema, {
			...input,
			timeSpentMs: BigInt(Math.trunc(input.timeSpentMs)),
		}),
	)
}

/**
 * Record that the player shared their accepted daily finish and get the id the
 * share link carries as `ref`. Rejects when there is no finish to share.
 */
export async function shareResult(
	input: {
		gameSlug: string
		puzzleDate?: string
		tap?: boolean
		action?: ShareAction
		hasPercentile?: boolean
	},
	client?: PuzzleServiceClient,
): Promise<string> {
	const c = client ?? createPuzzleServiceClient()
	if (input.tap === true) {
		trackBehavioralEvent({
			event: 'share_clicked',
			game_slug: input.gameSlug,
			action:
				input.action ??
				(typeof navigator !== 'undefined' && typeof navigator.share === 'function'
					? 'native_share'
					: 'copy_challenge'),
			has_percentile: input.hasPercentile ?? false,
		})
	}
	const res = await c.shareResult(
		create(ShareResultRequestSchema, {
			gameSlug: input.gameSlug.trim(),
			puzzleDate: input.puzzleDate?.trim() || undefined,
			tap: input.tap ?? false,
		}),
	)
	return res.shareId
}

/** One shared result for the landing page and the side-by-side result. Public. */
export async function getSharedResult(
	shareId: string,
	client?: PuzzleServiceClient,
): Promise<GetSharedResultResponse> {
	const c = client ?? createPuzzleServiceClient()
	return c.getSharedResult(create(GetSharedResultRequestSchema, { shareId: shareId.trim() }))
}
