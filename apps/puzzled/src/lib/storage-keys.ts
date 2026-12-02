/**
 * Centralized localStorage keys
 *
 * All localStorage keys should be defined here to ensure:
 * - Single source of truth
 * - Consistent naming convention
 * - Easy discovery and refactoring
 * - Prevent key collisions
 *
 * Naming convention: 'puzzled:{domain}:{key}'
 * - Use colons as separators
 * - Domain groups related keys
 * - Keep keys lowercase with hyphens
 */

// ==========================================
// Consent & Privacy
// ==========================================
export const SIGNAL_STORAGE_KEY = 'puzzled:signal'
export const CONSENT_KEY = `${SIGNAL_STORAGE_KEY}.consent`
/** The consent text version a saved choice was made under (see CONSENT_VERSION). */
export const CONSENT_VERSION_KEY = `${SIGNAL_STORAGE_KEY}.consent-version`

// ==========================================
// Sound & Audio
// ==========================================
export const SOUND_ENABLED_KEY = 'tryit:sound:enabled'

// ==========================================
// PWA & Prompts
// ==========================================
export const CAGE_SUDOKU_CUE_SEEN_KEY = 'tryit:game:killer-sudoku:cue-seen'
export const PWA_PROMPT_DISMISSED_KEY = 'tryit:pwa:prompt-dismissed'
export const SAVE_STREAK_DISMISSED_DAY_KEY = 'tryit:result:save-streak-dismissed-day'

// ==========================================
// Daily play continuity
// ==========================================
/** Same-tab in-progress daily board state; strictly necessary for reload recovery. */
export const DAILY_PLAY_DRAFT_PREFIX = 'tryit:play-draft:v2:'
export const DAILY_PLAY_DRAFT_TAB_KEY = 'tryit:play-draft-tab'
export const PAINT_MODE_CUE_SEEN_DAY_KEY = 'tryit:paint:mode-cue-seen-day'

// ==========================================
// Share challenge
// ==========================================
/** The share a visitor opened ({ shareId, gameSlug, dayKey }); read by the result screen to show both results. */
export const CHALLENGE_KEY = 'tryit:challenge:share'

// ==========================================
// Guest User Data
// ==========================================
export const GUEST_GAMES_KEY = 'tryit:guest:games'

// ==========================================
// Game Session (dynamic per game)
// ==========================================
/**
 * Get the localStorage key for tracking if a game was started today
 * @param gameSlug - The game identifier (e.g., 'word-guess', 'sudoku')
 * @param puzzleId - Optional puzzle ID for specific puzzle tracking
 */
export function getGameSessionKey(gameSlug: string, puzzleId?: string): string {
	return puzzleId ? `tryit:game:${gameSlug}:${puzzleId}:started` : `tryit:game:${gameSlug}:started`
}

/** Product day (YYYY-MM-DD) of this browser's first finished puzzle; gates the install offer. */
export const FIRST_FINISH_DAY_KEY = 'tryit:pwa:first-finish-day'
