/**
 * Puzzled Database Schema
 *
 * ARCHITECTURE: Apps store ONLY business data.
 * Platform (Sylphx) owns: Identity, Auth, Billing, Sessions, Security
 *
 * User references use `userId: uuid('user_id').notNull()` - no FK constraint.
 * Platform is source of truth for user data.
 */

import { relations, sql } from 'drizzle-orm'
import {
	bigint,
	boolean,
	check,
	date,
	doublePrecision,
	index,
	integer,
	jsonb,
	pgEnum,
	pgTable,
	primaryKey,
	text,
	timestamp,
	uniqueIndex,
	uuid,
} from 'drizzle-orm/pg-core'

// ==========================================
// ENUMS (Business Logic Only)
// ==========================================

/** Game completion status */
export const gameStatusEnum = pgEnum('game_status', ['in_progress', 'won', 'lost', 'abandoned'])

/** Game mode: daily puzzle or archive */
export const gameModeEnum = pgEnum('game_mode', ['daily', 'archive'])

/** Puzzle difficulty levels */
export const puzzleDifficultyEnum = pgEnum('puzzle_difficulty', ['easy', 'medium', 'hard'])

/** Win-back email sequence types */
export const winBackEmailTypeEnum = pgEnum('win_back_email_type', ['day7', 'day14', 'day30'])

/** Dead letter queue status */
export const dlqStatusEnum = pgEnum('dlq_status', ['pending', 'retrying', 'resolved', 'failed'])

/** Audit log action types */
export const auditActionEnum = pgEnum('audit_action', [
	'create',
	'update',
	'delete',
	'game_complete',
	'streak_update',
	'achievement_unlock',
	'admin_action',
	'admin_access',
])

/** Announcement display types */
export const announcementTypeEnum = pgEnum('announcement_type', [
	'info',
	'warning',
	'success',
	'maintenance',
])

// ==========================================
// ENUM TYPE EXPORTS (SSOT)
// ==========================================

/** Game status type */
export type GameStatus = (typeof gameStatusEnum.enumValues)[number]

/** Game mode type */
export type GameMode = (typeof gameModeEnum.enumValues)[number]

/** Puzzle difficulty type */
export type PuzzleDifficulty = (typeof puzzleDifficultyEnum.enumValues)[number]

/** Win-back email type */
export type WinBackEmailType = (typeof winBackEmailTypeEnum.enumValues)[number]

/** DLQ status type */
export type DLQStatus = (typeof dlqStatusEnum.enumValues)[number]

/** Audit action type */
export type AuditAction = (typeof auditActionEnum.enumValues)[number]

/** Announcement type */
export type AnnouncementType = (typeof announcementTypeEnum.enumValues)[number]

// ==========================================
// ENUM VALUE ARRAYS (For Zod Schemas)
// ==========================================

/** All game status values */
export const GAME_STATUS_VALUES = gameStatusEnum.enumValues

/** Game result statuses (won/lost only, not in_progress/abandoned) */
export const GAME_RESULT_STATUSES = ['won', 'lost'] as const satisfies readonly GameStatus[]
export type GameResultStatus = (typeof GAME_RESULT_STATUSES)[number]

/** All game mode values */
export const GAME_MODE_VALUES = gameModeEnum.enumValues

/** All puzzle difficulty values */
export const PUZZLE_DIFFICULTY_VALUES = puzzleDifficultyEnum.enumValues

/** DLQ status values */
export const DLQ_STATUS_VALUES = dlqStatusEnum.enumValues

// ==========================================
// USER PREFERENCES (App-Specific Settings)
// ==========================================

/**
 * App-specific user preferences.
 * userId is the platform user ID (no FK - platform is source of truth).
 */
export const userPreferences = pgTable(
	'user_preferences',
	{
		/** Platform user ID (primary key, no FK) */
		userId: uuid('user_id').primaryKey(),

		// Privacy Settings
		/** Whether user appears on public leaderboards */
		leaderboardVisible: boolean('leaderboard_visible').default(true).notNull(),

		// UI Preferences
		/** Compact mode for dense information display */
		compactMode: boolean('compact_mode').default(false).notNull(),

		// Language Preference
		/** User's preferred locale (e.g., 'en-US', 'zh-HK') */
		locale: text('locale').default('en-US'),

		// App-Specific Profile
		/** Optional in-app username (distinct from platform name) */
		username: text('username').unique(),
		/** User bio for profile display */
		bio: text('bio'),
		/** Whether profile is publicly visible */
		isPublicProfile: boolean('is_public_profile').default(false).notNull(),

		// Timestamps
		createdAt: timestamp('created_at').defaultNow().notNull(),
		updatedAt: timestamp('updated_at').defaultNow().notNull(),
	},
	(table) => [
		// Index for leaderboard visibility filtering
		index('user_preferences_leaderboard_visible_idx').on(table.leaderboardVisible),
	],
)

// ==========================================
// USER DISPLAY CACHE (For Leaderboards)
// ==========================================

/**
 * Cached user display data from platform.
 * Refreshed via webhooks for efficient leaderboard rendering and win-back emails.
 *
 * Email is stored for CAN-SPAM compliant marketing (users have opted in via notificationPreferences).
 */
export const userDisplayCache = pgTable('user_display_cache', {
	/** Platform user ID (primary key, no FK) */
	userId: uuid('user_id').primaryKey(),

	/** User email (for win-back emails - CAN-SPAM requires storing opted-in emails) */
	email: text('email'),

	/** Cached display name from platform */
	displayName: text('display_name'),

	/** Cached avatar URL from platform */
	avatarUrl: text('avatar_url'),

	/** When this cache entry was last refreshed */
	cachedAt: timestamp('cached_at').defaultNow().notNull(),
})

// ==========================================
// DAILY PUZZLES
// ==========================================

/**
 * Daily puzzles for all games.
 * No user reference - this is pure game content.
 */
export const dailyPuzzles = pgTable(
	'daily_puzzles',
	{
		id: uuid('id').primaryKey().defaultRandom(),
		/** Game identifier (e.g., 'wordle', 'number-game') */
		gameSlug: text('game_slug').notNull(),
		/** Date this puzzle is for */
		puzzleDate: timestamp('puzzle_date').notNull(),
		/** Puzzle configuration/data (game-specific JSON) */
		puzzleData: jsonb('puzzle_data').notNull(),
		/** Puzzle solution (game-specific JSON) */
		solution: jsonb('solution'),
		/** Difficulty level (null for games without difficulty) */
		difficulty: puzzleDifficultyEnum('difficulty'),
		/** Generation seed for reproducibility (YYYYMMDD format) */
		seed: integer('seed'),
		/** Generator algorithm version for migration tracking */
		generatorVersion: text('generator_version').default('v1.0'),
		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [
		// Unique: one puzzle per game per date per difficulty
		uniqueIndex('daily_puzzles_game_date_difficulty_idx').on(
			table.gameSlug,
			table.puzzleDate,
			table.difficulty,
		),
		index('daily_puzzles_date_idx').on(table.puzzleDate),
		index('daily_puzzles_game_slug_idx').on(table.gameSlug),
	],
)

// ==========================================
// GAME SESSIONS
// ==========================================

/**
 * Individual game play sessions.
 * Tracks game progress, attempts, and results.
 */
export const gameSessions = pgTable(
	'game_sessions',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** Platform user ID (no FK - platform is source of truth) */
		userId: uuid('user_id').notNull(),
		adoptedFromGuest: uuid('adopted_from_guest'),

		/** Game identifier */
		gameSlug: text('game_slug').notNull(),

		/** Reference to the puzzle being played */
		puzzleId: uuid('puzzle_id').references(() => dailyPuzzles.id, {
			onDelete: 'set null',
		}),

		/** Puzzle date (denormalized for query efficiency) */
		puzzleDate: timestamp('puzzle_date'),

		/** Difficulty level for games that support it */
		difficulty: puzzleDifficultyEnum('difficulty'),

		/** Game mode: daily or archive */
		mode: gameModeEnum('mode').default('daily').notNull(),

		/** Archive date (only set when mode = 'archive') */
		archiveDate: timestamp('archive_date'),

		/** Current game status */
		status: gameStatusEnum('status').default('in_progress').notNull(),

		/** Game state (game-specific JSON for resuming) */
		state: jsonb('state'),

		/** Final score (set on completion) */
		score: integer('score'),

		/** Number of attempts/guesses */
		attempts: integer('attempts').default(0).notNull(),

		/** Accepted Cryptogram hints; absent on historical finishes. */
		hintsUsed: bigint('hints_used', { mode: 'number' }),
		/** Synthetic verification finishes never enter public comparisons. */
		comparisonExcluded: boolean('comparison_excluded').default(false).notNull(),

		/** Time spent playing (milliseconds) */
		timeSpentMs: integer('time_spent_ms'),

		startedAt: timestamp('started_at').defaultNow().notNull(),
		completedAt: timestamp('completed_at'),
		completedAtUtc: timestamp('completed_at_utc', { withTimezone: true }),

		/**
		 * Product day key (YYYY-MM-DD in Asia/Hong_Kong) for ritual finishes.
		 * Sole instrumentation path for daily puzzle completers recompute — server-authored only.
		 */
		dayKey: text('day_key'),

		/** Module class: puzzle_ritual | entertainment_oracle */
		moduleClass: text('module_class'),

		/** True when this row is a qualifying ritual.completed equivalent */
		isRitual: boolean('is_ritual').default(false).notNull(),

		/** success | exhausted_fail | other_terminal */
		finishKind: text('finish_kind'),
	},
	(table) => [
		index('game_sessions_user_idx').on(table.userId),
		index('game_sessions_game_slug_idx').on(table.gameSlug),
		uniqueIndex('game_sessions_user_puzzle_idx').on(table.userId, table.puzzleId),
		index('game_sessions_date_idx').on(table.puzzleDate),
		index('game_sessions_user_game_slug_date_mode_idx').on(
			table.userId,
			table.gameSlug,
			table.puzzleDate,
			table.mode,
		),
		index('game_sessions_difficulty_idx').on(table.difficulty),
		index('game_sessions_completed_at_idx').on(table.completedAt),
		index('game_sessions_status_idx').on(table.status),
		index('game_sessions_archive_date_idx').on(table.archiveDate),
		index('game_sessions_game_slug_status_completed_idx').on(
			table.gameSlug,
			table.status,
			table.completedAt,
		),
		index('game_sessions_game_slug_completed_idx').on(table.gameSlug, table.completedAt),
		// daily puzzle completers recompute: day_key + is_ritual + module_class
		index('game_sessions_drc_day_key_idx').on(table.dayKey, table.isRitual, table.moduleClass),
		index('game_sessions_metric_cohort_idx')
			.on(table.userId, table.dayKey)
			.where(
				sql`${table.isRitual} = true AND ${table.moduleClass} = 'puzzle_ritual' AND ${table.status} IN ('won', 'lost')`,
			),
		// One ritual finish per user/module/product day (null puzzle_id safe)
		uniqueIndex('game_sessions_ritual_user_game_day_uidx')
			.on(table.userId, table.gameSlug, table.dayKey)
			.where(sql`${table.isRitual} = true AND ${table.dayKey} IS NOT NULL`),
	],
)

// ==========================================
// USER FREEZE DATA (Premium Feature)
// ==========================================

/**
 * Premium streak freeze feature.
 * Allows users to "freeze" their streak when they miss a day.
 *
 * NOTE: Streak tracking itself is handled by Platform SDK useStreak().
 * This table ONLY stores the app-specific freeze feature (premium perk).
 */
export const userFreezeData = pgTable(
	'user_freeze_data',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** Platform user ID (no FK) */
		userId: uuid('user_id').notNull().unique(),

		/** Available streak freezes */
		freezesAvailable: integer('freezes_available').default(0).notNull(),

		/** Total freezes used */
		freezesUsed: integer('freezes_used').default(0).notNull(),

		/** Auto-freeze enabled setting */
		autoFreezeEnabled: boolean('auto_freeze_enabled').default(true).notNull(),

		createdAt: timestamp('created_at').defaultNow().notNull(),
		updatedAt: timestamp('updated_at').defaultNow().notNull(),
	},
	(table) => [index('user_freeze_data_user_id_idx').on(table.userId)],
)

/** Milestone days that earned a streak freeze (granted once, ever). */
export const streakFreezeAwards = pgTable(
	'streak_freeze_awards',
	{
		userId: uuid('user_id').notNull(),
		dayKey: date('day_key', { mode: 'string' }).notNull(),
		/** False when the player already held the most freezes allowed */
		granted: boolean('granted').notNull(),
		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [primaryKey({ columns: [table.userId, table.dayKey] })],
)

/** Missed days a streak freeze covered. */
export const streakFreezeUses = pgTable(
	'streak_freeze_uses',
	{
		userId: uuid('user_id').notNull(),
		dayKey: date('day_key', { mode: 'string' }).notNull(),
		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [primaryKey({ columns: [table.userId, table.dayKey] })],
)

// ==========================================
// NOTIFICATION PREFERENCES
// ==========================================

/**
 * User notification preferences for this app.
 */
export const notificationPreferences = pgTable('notification_preferences', {
	id: uuid('id').primaryKey().defaultRandom(),

	/** Platform user ID (no FK) */
	userId: uuid('user_id').notNull().unique(),

	// Push Notifications
	/** Master push toggle */
	pushEnabled: boolean('push_enabled').default(true).notNull(),
	/** Daily puzzle reminder */
	pushDailyReminder: boolean('push_daily_reminder').default(true).notNull(),
	/** Streak at risk alerts */
	pushStreakAlert: boolean('push_streak_alert').default(true).notNull(),
	/** New game announcements */
	pushNewGames: boolean('push_new_games').default(true).notNull(),
	/** Daily reminder time (HH:mm format) */
	dailyReminderTime: text('daily_reminder_time').default('09:00'),
	/** IANA time zone the reminder time is read in (null reads as UTC) */
	timezone: text('timezone'),
	/** Local date of the last daily reminder sent (one per local day) */
	lastDailyReminderOn: date('last_daily_reminder_on', { mode: 'string' }),
	/** Fenced, expiring Jobs claim; delivery is recorded only on success. */
	dailyReminderClaimToken: uuid('daily_reminder_claim_token'),
	dailyReminderClaimOn: date('daily_reminder_claim_on', { mode: 'string' }),
	dailyReminderLeaseUntil: timestamp('daily_reminder_lease_until', { withTimezone: true }),

	// Email Notifications
	/** Master email toggle */
	emailEnabled: boolean('email_enabled').default(true).notNull(),
	/** Weekly stats digest */
	emailWeeklyDigest: boolean('email_weekly_digest').default(true).notNull(),
	/** Marketing emails (CAN-SPAM compliant) */
	emailMarketing: boolean('email_marketing').default(false).notNull(),

	createdAt: timestamp('created_at').defaultNow().notNull(),
	updatedAt: timestamp('updated_at').defaultNow().notNull(),
})

// ==========================================
// PUSH SUBSCRIPTIONS
// ==========================================

/**
 * Web Push subscription endpoints.
 */
export const pushSubscriptions = pgTable(
	'push_subscriptions',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** Platform user ID (no FK) */
		userId: uuid('user_id').notNull(),

		/** Push endpoint URL */
		endpoint: text('endpoint').notNull().unique(),

		/** P-256 public key */
		p256dh: text('p256dh').notNull(),

		/** Auth secret */
		auth: text('auth').notNull(),

		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [index('push_subscriptions_user_idx').on(table.userId)],
)

// NOTE: Referrals table REMOVED - Platform SDK useReferral() is used instead
// See: apps/puzzled/src/app/[locale]/(app)/referrals/_components/referrals-client.tsx

// ==========================================
// WIN-BACK EMAIL TRACKING
// ==========================================

/**
 * Track win-back email sequence for churned users.
 */
export const winBackEmails = pgTable(
	'win_back_emails',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** Platform user ID (no FK) */
		userId: uuid('user_id').notNull(),

		/** Email type in sequence */
		emailType: winBackEmailTypeEnum('email_type').notNull(),

		/** When email was sent */
		sentAt: timestamp('sent_at').defaultNow().notNull(),

		/** Promotion code (for day30 emails) */
		promotionCode: text('promotion_code'),

		/** Whether user returned after this email */
		userReturned: boolean('user_returned').default(false),
		returnedAt: timestamp('returned_at'),

		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [
		index('win_back_emails_user_idx').on(table.userId),
		index('win_back_emails_type_idx').on(table.emailType),
		index('win_back_emails_sent_at_idx').on(table.sentAt),
		// One email per type per user
		uniqueIndex('win_back_emails_user_type_idx').on(table.userId, table.emailType),
	],
)

// ==========================================
// AUDIT LOGS
// ==========================================

/**
 * Audit trail for important app actions.
 * Note: Auth/billing audit logs are handled by platform.
 */
export const auditLogs = pgTable(
	'audit_logs',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** User who was affected (no FK) */
		userId: uuid('user_id'),

		/** Actor who performed action (no FK) - for admin actions */
		actorId: uuid('actor_id'),

		/** Action type */
		action: auditActionEnum('action').notNull(),

		/** Resource type (e.g., 'game_session', 'achievement') */
		resourceType: text('resource_type').notNull(),

		/** Resource ID */
		resourceId: text('resource_id'),

		/** Additional context */
		metadata: jsonb('metadata').$type<Record<string, unknown>>(),

		/** Request IP (for admin actions) */
		ipAddress: text('ip_address'),

		/** User agent (for admin actions) */
		userAgent: text('user_agent'),

		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [
		index('audit_logs_user_idx').on(table.userId),
		index('audit_logs_actor_idx').on(table.actorId),
		index('audit_logs_action_idx').on(table.action),
		index('audit_logs_resource_idx').on(table.resourceType, table.resourceId),
		index('audit_logs_created_at_idx').on(table.createdAt),
	],
)

// ==========================================
// DEAD LETTER QUEUE
// ==========================================

/**
 * Failed workflow/job tracking for retry and debugging.
 */
export const deadLetterQueue = pgTable(
	'dead_letter_queue',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** Workflow/job name */
		workflowName: text('workflow_name').notNull(),

		/** External workflow run ID (e.g., Upstash) */
		workflowRunId: text('workflow_run_id'),

		/** Job payload */
		payload: jsonb('payload').$type<Record<string, unknown>>(),

		/** Error message */
		error: text('error').notNull(),

		/** Full error stack */
		errorStack: text('error_stack'),

		/** Current status */
		status: dlqStatusEnum('status').default('pending').notNull(),

		/** Retry count */
		retryCount: integer('retry_count').default(0).notNull(),

		/** Max retries allowed */
		maxRetries: integer('max_retries').default(3).notNull(),

		/** Last retry timestamp */
		lastRetryAt: timestamp('last_retry_at'),

		/** When successfully resolved */
		resolvedAt: timestamp('resolved_at'),

		/** Additional context */
		metadata: jsonb('metadata').$type<Record<string, unknown>>(),

		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [
		index('dlq_workflow_name_idx').on(table.workflowName),
		index('dlq_status_idx').on(table.status),
		index('dlq_created_at_idx').on(table.createdAt),
	],
)

// ==========================================
// WEBHOOK EVENTS (Idempotency)
// ==========================================

/**
 * Track processed webhook events for idempotency.
 * Note: Billing webhooks are handled by platform.
 * This is for app-specific webhooks only.
 */
export const webhookEvents = pgTable(
	'webhook_events',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		/** External event ID (for idempotency) */
		eventId: text('event_id').notNull().unique(),

		/** Event type/name */
		eventType: text('event_type').notNull(),

		/** External event timestamp */
		eventCreatedAt: timestamp('event_created_at').notNull(),

		/** When we processed it */
		processedAt: timestamp('processed_at').defaultNow().notNull(),

		/** Related resource ID (optional) */
		resourceId: text('resource_id'),
	},
	(table) => [
		index('webhook_events_event_idx').on(table.eventId),
		index('webhook_events_resource_created_idx').on(table.resourceId, table.eventCreatedAt),
	],
)

// ==========================================
// FORMER PUZZLED PLUS BILLING (Sylphx Money now holds subscriptions, access
// and the ledger)
// ==========================================
// Kept until the contract migration after Money live proof: that migration
// (after 2026-10-02, once Money is read back live on Puzzled and the rows are
// archived) retires these tables. Until then they are defined here only so
// schema/migration parity holds, under their original table, index and
// constraint names. No app or server code reads or writes them; a test
// (account_deletion.rs, retiring_billing_tables_have_no_runtime_reader) fails
// if any does.

/** One Stripe customer per account (former; see the section note). */
export const billingCustomers = pgTable('billing_customers', {
	/** Platform user ID (no FK) */
	userId: uuid('user_id').primaryKey(),
	stripeCustomerId: text('stripe_customer_id').notNull().unique(),
	createdAt: timestamp('created_at').defaultNow().notNull(),
})

/**
 * The last state read back from Stripe for each subscription. Entitlement is
 * derived from these rows; a webhook is only a hint to read Stripe again.
 */
export const billingSubscriptions = pgTable(
	'billing_subscriptions',
	{
		stripeSubscriptionId: text('stripe_subscription_id').primaryKey(),
		/** Platform user ID (no FK); null once the account is erased */
		userId: uuid('user_id'),
		stripeCustomerId: text('stripe_customer_id').notNull(),
		planId: text('plan_id').notNull(),
		status: text('status').notNull(),
		currentPeriodEnd: timestamp('current_period_end').notNull(),
		cancelAtPeriodEnd: boolean('cancel_at_period_end').default(false).notNull(),
		startedAt: timestamp('started_at').notNull(),
		updatedAt: timestamp('updated_at').defaultNow().notNull(),
		/** First-touch campaign tags copied from Stripe metadata at checkout */
		attribution: jsonb('attribution'),
	},
	(table) => [index('billing_subscriptions_user_id_idx').on(table.userId)],
)

/**
 * Append-only money ledger: one row per Stripe payment (invoice) or refund.
 * Amounts are signed integer minor units; a refund is a new negative row.
 */
export const billingLedger = pgTable(
	'billing_ledger',
	{
		id: uuid('id').primaryKey().defaultRandom(),
		/** Stripe invoice id (payment) or refund id (refund) */
		sourceId: text('source_id').notNull().unique(),
		kind: text('kind').notNull(),
		/** Platform user ID (no FK); null once the account is erased */
		userId: uuid('user_id'),
		stripeCustomerId: text('stripe_customer_id').notNull(),
		stripeSubscriptionId: text('stripe_subscription_id'),
		currency: text('currency').notNull(),
		amountMinor: bigint('amount_minor', { mode: 'number' }).notNull(),
		occurredAt: timestamp('occurred_at').notNull(),
		recordedAt: timestamp('recorded_at').defaultNow().notNull(),
	},
	(table) => [index('billing_ledger_user_id_idx').on(table.userId)],
)

/**
 * The Sylphx Auth subject that signs a player in, kept as the exact text Auth
 * published (another system's id, never decoded), mapped to Puzzled's own
 * player id. Both `principal-<uuid>` and the TypeID `usr_…` reach the same
 * player. Written by the api.
 */
export const authSubjects = pgTable(
	'auth_subjects',
	{
		subject: text('subject').primaryKey(), // identifiers: allow another system's id (Sylphx Auth subject), kept as published
		userId: uuid('user_id').notNull(),
		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [index('auth_subjects_user_id_idx').on(table.userId)],
)

/**
 * First-touch campaign tags (utm_*, ref) of the landing that led to sign-up,
 * one row per account, written once when the account is created.
 */
export const accountAttribution = pgTable('account_attribution', {
	/** Platform user ID (no FK) */
	userId: uuid('user_id').primaryKey(),
	utmSource: text('utm_source'),
	utmMedium: text('utm_medium'),
	utmCampaign: text('utm_campaign'),
	utmTerm: text('utm_term'),
	utmContent: text('utm_content'),
	ref: text('ref'),
	landingPath: text('landing_path'),
	landedAt: timestamp('landed_at'),
	recordedAt: timestamp('recorded_at').defaultNow().notNull(),
})

/**
 * Conversions to report back to Tryit: one row per account and event
 * (`signup`, `purchase`), queued only for an account with a Tryit `ref`, sent
 * once and retried by the sweep until reported or given up.
 */
export const tryitConversions = pgTable(
	'tryit_conversions',
	{
		userId: uuid('user_id').notNull(),
		event: text('event').notNull(),
		ref: text('ref').notNull(),
		occurredAt: timestamp('occurred_at').notNull(),
		attempts: integer('attempts').default(0).notNull(),
		lastAttemptAt: timestamp('last_attempt_at'),
		lastError: text('last_error'),
		reportedAt: timestamp('reported_at'),
		gaveUpAt: timestamp('gave_up_at'),
	},
	(table) => [
		primaryKey({ columns: [table.userId, table.event] }),
		check('tryit_conversions_event_check', sql`${table.event} IN ('signup', 'purchase')`),
		index('tryit_conversions_pending_idx')
			.on(table.lastAttemptAt)
			.where(sql`${table.reportedAt} IS NULL AND ${table.gaveUpAt} IS NULL`),
	],
)

/**
 * A shared daily result. The share link carries `id` as `ref`; the row holds
 * only what the result card shows (never a solution), and `share_count` counts
 * share taps. One row per player, module and product day.
 */
export const resultShares = pgTable(
	'result_shares',
	{
		/** UUIDv7 minted by the api */
		id: uuid('id').primaryKey(),
		/** Platform user ID or guest-day ID (no FK) */
		userId: uuid('user_id').notNull(),
		adoptedFromGuest: uuid('adopted_from_guest'),
		gameSlug: text('game_slug').notNull(),
		dayKey: text('day_key').notNull(),
		difficulty: text('difficulty'),
		status: text('status').notNull(),
		attempts: integer('attempts').notNull(),
		score: integer('score'),
		timeSpentMs: integer('time_spent_ms'),
		/** The sharer's same-day streak when the share was made; null when none. */
		streak: integer('streak'),
		shareCount: integer('share_count').default(0).notNull(),
		createdAt: timestamp('created_at').defaultNow().notNull(),
		lastSharedAt: timestamp('last_shared_at').defaultNow().notNull(),
	},
	(table) => [
		uniqueIndex('result_shares_user_game_day_uidx').on(table.userId, table.gameSlug, table.dayKey),
	],
)

/**
 * The buyer's immediate-supply consent, one row per checkout started through
 * Sylphx Money: access now, and the 14-day cancellation right is lost.
 */
export const checkoutConsents = pgTable(
	'checkout_consents',
	{
		/** UUIDv7 minted by the api */
		id: uuid('id').primaryKey(),
		/** Platform user ID (no FK) */
		userId: uuid('user_id').notNull(),
		planId: text('plan_id').notNull(),
		priceKey: text('price_key').notNull(),
		locale: text('locale').notNull(),
		statement: text('statement').notNull(),
		consentedAt: timestamp('consented_at').defaultNow().notNull(),
	},
	(t) => [index('checkout_consents_user_id_idx').on(t.userId)],
)

/**
 * The reverse trial: every game for seven days after a player's third finished
 * day. One row per account is the one-grant rule; it stays after the trial ends.
 */
export const plusTrials = pgTable('plus_trials', {
	/** Platform user ID (no FK) */
	userId: uuid('user_id').primaryKey(),
	startedAt: timestamp('started_at').defaultNow().notNull(),
	endsAt: timestamp('ends_at').notNull(),
})

/** A family plan owner and the invite code members join with. */
export const familyGroups = pgTable('family_groups', {
	ownerUserId: uuid('owner_user_id').primaryKey(),
	inviteCode: text('invite_code').notNull().unique(),
	createdAt: timestamp('created_at').defaultNow().notNull(),
})

/** Members of a family plan (the owner is not listed here). */
export const familyMembers = pgTable(
	'family_members',
	{
		memberUserId: uuid('member_user_id').primaryKey(),
		ownerUserId: uuid('owner_user_id').notNull(),
		joinedAt: timestamp('joined_at').defaultNow().notNull(),
	},
	(table) => [index('family_members_owner_user_id_idx').on(table.ownerUserId)],
)

// ==========================================
// ANNOUNCEMENTS
// ==========================================

/**
 * System-wide announcements and notifications.
 */
export const announcements = pgTable('announcements', {
	id: uuid('id').primaryKey().defaultRandom(),

	title: text('title').notNull(),
	content: text('content').notNull(),
	type: announcementTypeEnum('type').default('info').notNull(),

	/** Whether announcement is currently active */
	isActive: boolean('is_active').default(true).notNull(),

	// Targeting
	/** Show to all users */
	targetAllUsers: boolean('target_all_users').default(true).notNull(),
	/** Show only to premium users (determined via platform SDK) */
	targetPremiumOnly: boolean('target_premium_only').default(false).notNull(),

	// Display Options
	/** Can user dismiss this announcement */
	dismissible: boolean('dismissible').default(true).notNull(),
	/** Show only once per user */
	showOnce: boolean('show_once').default(false).notNull(),

	// Scheduling
	startsAt: timestamp('starts_at'),
	endsAt: timestamp('ends_at'),

	/** Admin who created (no FK - platform user ID) */
	createdBy: uuid('created_by'),

	createdAt: timestamp('created_at').defaultNow().notNull(),
	updatedAt: timestamp('updated_at').defaultNow().notNull(),
})

/**
 * Track which users dismissed which announcements.
 */
export const announcementDismissals = pgTable(
	'announcement_dismissals',
	{
		id: uuid('id').primaryKey().defaultRandom(),

		announcementId: uuid('announcement_id')
			.notNull()
			.references(() => announcements.id, { onDelete: 'cascade' }),

		/** Platform user ID (no FK) */
		userId: uuid('user_id').notNull(),

		dismissedAt: timestamp('dismissed_at').defaultNow().notNull(),
	},
	(table) => [
		uniqueIndex('announcement_dismissals_unique_idx').on(table.announcementId, table.userId),
	],
)

// NOTE: Feature flags table REMOVED - Platform SDK useFeatureFlags() is used instead
// See: packages/sdk/src/react/flags-hooks.ts

// ==========================================
// APP SETTINGS (Key-Value Store)
// ==========================================

/**
 * App-wide configuration settings.
 */
export const appSettings = pgTable('app_settings', {
	/** Setting key */
	key: text('key').primaryKey(),

	/** Setting value (JSON) */
	value: jsonb('value').$type<unknown>().notNull(),

	/** Description */
	description: text('description'),

	updatedAt: timestamp('updated_at').defaultNow().notNull(),

	/** Admin who last updated (no FK - platform user ID) */
	updatedBy: uuid('updated_by'),
})

/** Type-safe setting keys */
export type AppSettingKey = 'puzzle_generator_model' | 'maintenance_mode' | 'daily_puzzle_time'

// ==========================================
// RELATIONS
// ==========================================

export const userPreferencesRelations = relations(userPreferences, ({ many: _many }) => ({
	// User preferences can be linked to game sessions for queries
	// but the actual relation is via userId, not FK
}))

export const dailyPuzzlesRelations = relations(dailyPuzzles, ({ many }) => ({
	sessions: many(gameSessions),
}))

export const gameSessionsRelations = relations(gameSessions, ({ one }) => ({
	puzzle: one(dailyPuzzles, {
		fields: [gameSessions.puzzleId],
		references: [dailyPuzzles.id],
	}),
}))

export const announcementsRelations = relations(announcements, ({ many }) => ({
	dismissals: many(announcementDismissals),
}))

export const announcementDismissalsRelations = relations(announcementDismissals, ({ one }) => ({
	announcement: one(announcements, {
		fields: [announcementDismissals.announcementId],
		references: [announcements.id],
	}),
}))

// ==========================================
// TYPE EXPORTS
// ==========================================

// User Preferences
export type UserPreferences = typeof userPreferences.$inferSelect
export type NewUserPreferences = typeof userPreferences.$inferInsert

// User Display Cache
export type UserDisplayCache = typeof userDisplayCache.$inferSelect
export type NewUserDisplayCache = typeof userDisplayCache.$inferInsert

// Daily Puzzles
export type DailyPuzzle = typeof dailyPuzzles.$inferSelect
export type NewDailyPuzzle = typeof dailyPuzzles.$inferInsert

// Game Sessions
export type GameSession = typeof gameSessions.$inferSelect
export type NewGameSession = typeof gameSessions.$inferInsert

// User Freeze Data (premium streak freeze feature)
export type UserFreezeData = typeof userFreezeData.$inferSelect
export type NewUserFreezeData = typeof userFreezeData.$inferInsert

// Notification Preferences
export type NotificationPreference = typeof notificationPreferences.$inferSelect
export type NewNotificationPreference = typeof notificationPreferences.$inferInsert

// Push Subscriptions
export type PushSubscription = typeof pushSubscriptions.$inferSelect
export type NewPushSubscription = typeof pushSubscriptions.$inferInsert

// NOTE: Referral types removed - use Platform SDK useReferral() instead

// Win-Back Emails
export type WinBackEmail = typeof winBackEmails.$inferSelect
export type NewWinBackEmail = typeof winBackEmails.$inferInsert

// Audit Logs
export type AuditLog = typeof auditLogs.$inferSelect
export type NewAuditLog = typeof auditLogs.$inferInsert

// Dead Letter Queue
export type DeadLetterQueueEntry = typeof deadLetterQueue.$inferSelect
export type NewDeadLetterQueueEntry = typeof deadLetterQueue.$inferInsert

// Webhook Events
export type WebhookEvent = typeof webhookEvents.$inferSelect
export type NewWebhookEvent = typeof webhookEvents.$inferInsert

// Announcements
export type Announcement = typeof announcements.$inferSelect
export type NewAnnouncement = typeof announcements.$inferInsert

// Announcement Dismissals
export type AnnouncementDismissal = typeof announcementDismissals.$inferSelect
export type NewAnnouncementDismissal = typeof announcementDismissals.$inferInsert

// NOTE: Feature flag types removed - use Platform SDK useFeatureFlags() instead

// App Settings
export type AppSetting = typeof appSettings.$inferSelect
export type NewAppSetting = typeof appSettings.$inferInsert

/** Server-issued browser credentials; plaintext never reaches the database. */
export const guestCredentials = pgTable(
	'guest_credentials',
	{
		tokenHash: text('token_hash').primaryKey(), // identifiers: allow credential digest lookup key, not an entity id
		userId: uuid('user_id').notNull().unique('guest_credentials_user_id_key'),
		adoptedUserId: uuid('adopted_user_id'),
		revokedAt: timestamp('revoked_at'),
		revocationReason: text('revocation_reason'),
		provenance: text('provenance').notNull(),
		createdAt: timestamp('created_at').defaultNow().notNull(),
	},
	(table) => [
		index('guest_credentials_adopted_user_id_idx').on(table.adoptedUserId),
		check('guest_credentials_provenance_check', sql`${table.provenance} = 'server_issued'`),
		check(
			'guest_credentials_revocation_check',
			sql`(
			(${table.revokedAt} IS NULL AND ${table.revocationReason} IS NULL AND ${table.adoptedUserId} IS NULL)
			OR (${table.revokedAt} IS NOT NULL AND ${table.revocationReason} IS NOT NULL AND ${table.revocationReason} = 'adopted' AND ${table.adoptedUserId} IS NOT NULL)
			OR (${table.revokedAt} IS NOT NULL AND ${table.revocationReason} IS NOT NULL AND ${table.revocationReason} = 'account_collision' AND ${table.adoptedUserId} IS NULL)
        )`,
		),
	],
)

/** Anonymous first-party event rows; no player identity or browser cookie. */
export const funnelEvents = pgTable(
	'funnel_events',
	{
		id: uuid('id').primaryKey(),
		occurredAt: timestamp('occurred_at', { withTimezone: true }).notNull().defaultNow(),
		event: text('event').notNull(),
		path: text('path'),
		gameSlug: text('game_slug'),
		metric: text('metric'),
		value: doublePrecision('value'),
		rating: text('rating'),
		params: jsonb('params'),
	},
	(table) => [
		index('funnel_events_event_time_idx').on(table.event, table.occurredAt),
		check(
			'funnel_events_event_check_widened',
			sql`${table.event} IN ('landing', 'game_start', 'signup', 'web_vitals', 'share_landing', 'game_complete', 'game_abandon', 'hint_used', 'share_clicked', 'paywall_hit', 'pwa_install_prompted', 'pwa_installed', 'push_opted_in', 'save_streak_prompted', 'save_streak_clicked')`,
		),
	],
)

/** Retry deduplication only; erased with the account, not linked from event rows. */
export const funnelSignupReceipts = pgTable('funnel_signup_receipts', {
	userId: uuid('user_id').primaryKey(),
})

// Scheduled aggregate reports (read by the api; no player ids in these reports).
export const metricDays = pgTable('metric_days', {
	id: uuid('id').primaryKey().notNull(),
	dayKey: text('day_key').unique().notNull(),
	report: jsonb('report').notNull(),
	generatedAt: timestamp('generated_at', { withTimezone: true }).defaultNow().notNull(),
})
export const metricCounters = pgTable(
	'metric_counters',
	{
		dayKey: text('day_key').notNull(),
		event: text('event').notNull(),
		count: bigint('count', { mode: 'number' }).default(0).notNull(),
	},
	(t) => [
		primaryKey({ name: 'metric_counters_pkey', columns: [t.dayKey, t.event] }),
		check(
			'metric_counters_event_check',
			sql`${t.event} IN ('share', 'free_finish_ok', 'free_finish_failed')`,
		),
	],
)
export const shareLandings = pgTable(
	'share_landings',
	{
		userId: uuid('user_id').notNull(),
		shareId: uuid('share_id')
			.notNull()
			.references(() => resultShares.id, { onDelete: 'cascade' }),
		dayKey: text('day_key').notNull(),
		landedAt: timestamp('landed_at', { withTimezone: true }).defaultNow().notNull(),
	},
	(t) => [
		primaryKey({ name: 'share_landings_pkey', columns: [t.userId, t.shareId, t.dayKey] }),
		index('share_landings_day_idx').on(t.dayKey),
	],
)
export const metricAudiences = pgTable(
	'metric_audiences',
	{
		userId: uuid('user_id').notNull(),
		dayKey: text('day_key').notNull(),
		paid: boolean('paid').notNull(),
	},
	(t) => [primaryKey({ name: 'metric_audiences_pkey', columns: [t.userId, t.dayKey] })],
)
export const metricAlertOutbox = pgTable(
	'metric_alert_outbox',
	{
		dayKey: text('day_key').notNull(),
		signal: text('signal').notNull(),
		emittedAt: timestamp('emitted_at', { withTimezone: true }),
	},
	(t) => [primaryKey({ name: 'metric_alert_outbox_pkey', columns: [t.dayKey, t.signal] })],
)

/** Lookup hints for Money checkout returns; never an ownership or payment record. */
export const checkoutSessionAliases = pgTable('checkout_session_aliases', {
	id: uuid('id').primaryKey(),
	processorSessionId: text('processor_session_id')
		.notNull()
		.unique('checkout_session_aliases_processor_session_id_key'),
	moneySessionId: text('money_session_id').notNull(),
})

/** Retained normal checkout requests; ambiguous calls are recovered by named read. */
export const checkoutAttempts = pgTable(
	'checkout_attempts',
	{
		userId: uuid('user_id').notNull(),
		requestId: uuid('request_id').notNull(),
		moneySessionId: text('money_session_id')
			.notNull()
			.unique('checkout_attempts_money_session_id_key'),
		request: jsonb('request').notNull(),
		state: text('state').notNull().default('pending'),
		createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
	},
	(table) => [
		primaryKey({ name: 'checkout_attempts_pkey', columns: [table.userId, table.requestId] }),
		index('checkout_attempts_latest').on(table.userId, table.createdAt.desc().nullsFirst()),
		check('checkout_attempts_state_check', sql`${table.state} IN ('pending', 'ready', 'refused')`),
	],
)

/**
 * The games each player chose to play free on a product day (Asia/Hong_Kong).
 * The Rust api reads them on serve and claims one on the first graded write.
 */
export const dailyFreePicks = pgTable(
	'daily_free_picks',
	{
		userId: uuid('user_id').notNull(),
		dayKey: date('day_key', { mode: 'string' }).notNull(),
		gameSlug: text('game_slug').notNull(),
		startedAt: timestamp('started_at', { withTimezone: true }).notNull().defaultNow(),
		// Point-in-time start provenance, written only with a new pick; NULL = not collected.
		claimedVia: text('claimed_via'),
		guestEntry: boolean('guest_entry'),
		comparisonExcluded: boolean('comparison_excluded'),
	},
	(table) => [
		primaryKey({
			name: 'daily_free_picks_pkey',
			columns: [table.userId, table.dayKey, table.gameSlug],
		}),
		check(
			'daily_free_picks_claimed_via_check',
			sql`${table.claimedVia} IN ('start', 'guess', 'finish')`,
		),
	],
)

/** Auth-attested synthetic buyers, registered before their first product sign-in. */
export const syntheticFixtures = pgTable('synthetic_fixtures', {
	userId: uuid('user_id').primaryKey(),
	fixtureKey: text('fixture_key').notNull().unique('synthetic_fixtures_fixture_key_key'),
	authSubject: text('auth_subject').notNull().unique('synthetic_fixtures_auth_subject_key'),
	syntheticTime: timestamp('synthetic_time', { withTimezone: true }).notNull(),
	registeredAt: timestamp('registered_at', { withTimezone: true }).notNull().defaultNow(),
})

/** Server wall-clock starts for ranked native daily play. */
export const nativeDailyStarts = pgTable(
	'native_daily_starts',
	{
		userId: uuid('user_id').notNull(),
		dayKey: date('day_key', { mode: 'string' }).notNull(),
		gameSlug: text('game_slug').notNull(),
		difficulty: text('difficulty').notNull(),
		startedAt: timestamp('started_at', { withTimezone: true })
			.notNull()
			.default(sql`clock_timestamp()`),
	},
	(table) => [
		primaryKey({
			name: 'native_daily_starts_pkey',
			columns: [table.userId, table.dayKey, table.gameSlug, table.difficulty],
		}),
	],
)

/** Store grants; raw receipts are never stored. */
export const storePurchases = pgTable(
	'store_purchases',
	{
		provider: text('provider').notNull(),
		receiptHash: text('receipt_hash').notNull(),
		userId: uuid('user_id'),
		sku: text('sku').notNull(),
		ownership: text('ownership').notNull(),
		startsAt: timestamp('starts_at', { withTimezone: true }).notNull(),
		expiresAt: timestamp('expires_at', { withTimezone: true }).notNull(),
		observedAt: timestamp('observed_at', { withTimezone: true }).notNull(),
		revoked: boolean('revoked').notNull(),
		familyKey: text('family_key'),
		detached: boolean('detached').notNull().default(false),
	},
	(table) => [
		primaryKey({ name: 'store_purchases_pkey', columns: [table.provider, table.receiptHash] }),
		index('store_purchases_family_idx')
			.on(table.provider, table.familyKey)
			.where(sql`${table.familyKey} IS NOT NULL`),
		index('store_purchases_user_idx')
			.on(table.userId, table.expiresAt)
			.where(sql`${table.userId} IS NOT NULL`),
	],
)
