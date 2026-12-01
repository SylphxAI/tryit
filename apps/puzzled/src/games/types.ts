/**
 * Core game types and interfaces for modular game system
 *
 * PLUG-AND-PLAY ARCHITECTURE:
 * Each game is a self-contained module. Adding a new game:
 * 1. Create folder: /src/games/[game-slug]/
 * 2. Implement GameConfig with all required fields
 * 3. Create components/how-to-play.tsx for game rules
 * 4. Create translations/ folder with en.json (+ other locales)
 * 5. Register in /src/games/registry.ts
 *
 * That's it - no other files need to be modified.
 *
 * SECURITY ARCHITECTURE:
 * - Client NEVER calculates score
 * - Client sends submission data (moves, final state, etc.)
 * - The Rust core (`crates/puzzled-core` `validate_and_score`) validates and
 *   scores every submission; this package renders and captures input only
 */

// ==========================================
// Constants
// ==========================================

/**
 * Default launch date for all games.
 * Used for day-number calculations (seed = days since launch).
 * DO NOT CHANGE after initial release - breaks historical puzzles.
 */
export const DEFAULT_LAUNCH_DATE = new Date('2024-01-01')

// ==========================================
// Game Classification
// ==========================================

/**
 * Primary game category for UI grouping
 */
export type GameCategory = 'word' | 'logic' | 'math' | 'spatial'

/**
 * Skills/abilities tested by a game
 * Used for filtering, recommendations, and skill badges
 */
export type GameSkill =
	| 'vocabulary' // Word knowledge
	| 'spelling' // Spelling ability
	| 'association' // Word/concept association
	| 'logic' // Logical deduction
	| 'arithmetic' // Math operations
	| 'pattern' // Pattern recognition
	| 'spatial' // Spatial reasoning
	| 'memory' // Memory/recall

/**
 * Base difficulty level (for games without difficulty selection)
 */
export type GameDifficulty = 'easy' | 'medium' | 'hard'

/**
 * Puzzle difficulty level (for games with difficulty selection)
 * Used when a game supports multiple difficulty levels
 */
export type PuzzleDifficulty = 'easy' | 'medium' | 'hard'

/** All valid puzzle difficulty values */
export const PUZZLE_DIFFICULTY_VALUES = ['easy', 'medium', 'hard'] as const

/**
 * Difficulty configuration for games that support difficulty selection
 * Each level defines how the puzzle should be generated differently
 */
export interface DifficultyLevelConfig {
	/** The difficulty level identifier */
	level: PuzzleDifficulty
	/** Translation key for the difficulty name (e.g., 'easy' -> t('common.difficulty.easy')) */
	labelKey: string
	/** Description of what makes this difficulty different */
	descriptionKey: string
	/** Parameters passed to puzzle generation (game-specific) */
	params: Record<string, unknown>
}

// ==========================================
// Submission & Result Types
// ==========================================

/**
 * What client sends to server when game ends
 * NOTE: NO score field - score is calculated server-side
 */
export type GameSubmission = {
	/** Claimed game outcome */
	status: 'won' | 'lost'
	/** Number of attempts/guesses made */
	attempts: number
	/** Time spent playing in milliseconds */
	timeSpentMs: number
	/**
	 * Game-specific data for server validation
	 * Each game defines what data it needs:
	 * - Wordle: { guesses: string[] }
	 * - Sudoku: { finalGrid: number[][] }
	 * - Queens: { finalGrid: boolean[][], regions: number[][] }
	 * - etc.
	 */
	data: unknown
}

/**
 * Result returned by server after validating submission
 * Server calculates score - client never does
 */
export type GameResult =
	| {
			valid: true
			/** Server-verified status (may differ from claimed if cheating detected) */
			status: 'won' | 'lost'
			/** Server-calculated score */
			score: number
	  }
	| {
			valid: false
			error: string
	  }

// ==========================================
// Parsed Puzzle Type
// ==========================================

/**
 * Parsed puzzle result from server data
 * Returned by GameConfig.parsePuzzleData()
 */
export interface ParsedPuzzle<TPuzzleData, TSolution> {
	puzzleData: TPuzzleData
	solution: TSolution
}

/**
 * Client-only puzzle data parser
 *
 * Use this in client components; it does not need the game config.
 *
 * IMPORTANT: This throws an error if the data format is invalid.
 * In production, the server always provides valid { puzzleData, solution } format.
 *
 * @param data - Raw puzzle data from server
 * @returns Parsed puzzle with puzzleData and solution
 * @throws Error if data format is invalid
 */
export function parsePuzzleDataClient<TPuzzleData, TSolution>(
	data: unknown,
): ParsedPuzzle<TPuzzleData, TSolution> {
	if (!data || typeof data !== 'object' || !('puzzleData' in data) || !('solution' in data)) {
		throw new Error('[Game] Invalid puzzle data format - expected {puzzleData, solution}')
	}
	return data as ParsedPuzzle<TPuzzleData, TSolution>
}

// ==========================================
// Stats Types
// ==========================================

export type GameMode = 'daily' | 'archive'

/**
 * Props passed to all game components
 * This is the contract between GameRenderer and individual games
 *
 * Note: Props are optional to support default values in game components.
 * GameRenderer always provides puzzleId, puzzleData, and mode.
 * puzzleData is typed as unknown because GameRenderer is generic.
 * Each game component should use parsePuzzleDataClient() for type-safe parsing.
 */
export interface GameProps {
	/** Unique puzzle identifier (always provided by GameRenderer) */
	puzzleId?: string
	/** Puzzle data (game-specific, always provided by GameRenderer) */
	puzzleData?: unknown
	/** Product day key (YYYY-MM-DD) when known — used for ritual share deep links */
	puzzleDate?: string
	/** Game mode (default: 'daily') */
	mode?: GameMode
	/** Difficulty level for games that support it (provided by GameRenderer) */
	difficulty?: PuzzleDifficulty
	/** Callback when game completes */
	onComplete?: (result: { status: 'won' | 'lost'; stats: GameCompletionStats }) => void
}

/**
 * Stats returned when game completes
 * Used for UI display, leaderboards, and percentile calculations
 * Score is added after server validation (client never calculates it)
 */
export interface GameCompletionStats {
	status?: 'won' | 'lost'
	attempts?: number
	maxAttempts?: number
	timeSpentMs?: number
	mistakes?: number
	hintsUsed?: number
	/** Server-calculated score - only present after server response */
	score?: number
}

/**
 * Stats for share text generation
 * Extends completion stats with guaranteed status
 */
export interface GameShareStats extends GameCompletionStats {
	status: 'won' | 'lost'
	/** Server-calculated score (added after server response) */
	score?: number
}

// ==========================================
// Puzzle Generation Types
// ==========================================

/**
 * Puzzle generation strategy
 * - 'seed': Deterministic from seed (e.g., Wordle uses word list) - infinite, never fails
 * - 'llm': Uses LLM to generate - may fail, NO silent fallback
 *
 * See docs/PUZZLE_GENERATION.md for architecture details.
 */
export type PuzzleGenerationStrategy = 'seed' | 'llm'

/**
 * Result from LLM puzzle generator
 */
export type LLMGeneratorResult = {
	success: boolean
	puzzleData?: unknown
	solution?: unknown
	error?: string
}

/**
 * Result from puzzle generation workflow
 */
export type PuzzleGenerationResult = {
	success: boolean
	gameSlug: string
	gameName: string
	strategy: PuzzleGenerationStrategy
	error?: string
}

/**
 * Display metadata for UI rendering
 * Translations use these keys: games.[slug].tagline, games.[slug].highlight
 *
 * Colors are defined via theme token - see theme-colors.ts for definitions.
 * This ensures all Tailwind classes are static (tree-shakeable).
 */
export interface GameDisplayMeta {
	/** Translation key suffix for tagline (e.g., 'wordle' -> 'games.wordle.tagline') */
	taglineKey: string
	/** Translation key suffix for highlight text */
	highlightKey: string
	/** Estimated time to complete, in whole minutes. */
	durationMinutes: number
	/** Color theme token - all color classes derived from this */
	theme: import('./theme-colors').GameColorTheme
}

// ==========================================
// Game Configuration Interface
// ==========================================

/**
 * Configuration for a game module
 * Each game implements this interface to be registered in the system
 *
 * The play route and the instructions registry own their UI components.
 *
 * Grading is not a game module concern: the Rust core owns validation and
 * scoring for every game, so a client cannot assert a finish or a score.
 */
export interface GameConfig<
	_TPuzzleData = unknown,
	_TSolution = unknown,
	_TGuess = unknown,
	_TGuessResult = unknown,
> {
	// ==========================================
	// Metadata
	// ==========================================
	slug: string
	name: string
	description: string

	sortOrder: number

	// ==========================================
	// Classification (for UI filtering/grouping)
	// ==========================================

	/** Primary category for grouping */
	category: GameCategory
	/** Skills tested by this game (for filtering and recommendations) */
	skills: GameSkill[]
	/** Base difficulty level (for games without difficulty selection) */
	difficulty: GameDifficulty

	/** Display metadata for UI rendering */
	display: GameDisplayMeta

	// ==========================================
	// Difficulty Selection (optional)
	// ==========================================

	/**
	 * Whether this game supports player-selectable difficulty levels
	 * If true, difficultyLevels must be provided
	 *
	 * When supportsDifficulty is true:
	 * - Multiple puzzles are generated per day (one per difficulty)
	 * - Player can choose which difficulty to play
	 * - Completing ANY difficulty counts for streak (only once per day)
	 * - Stats track completions per difficulty
	 */
	supportsDifficulty?: boolean

	/**
	 * Available difficulty levels for this game
	 * Required when supportsDifficulty is true
	 * Order determines display order in UI (first = default)
	 */
	difficultyLevels?: DifficultyLevelConfig[]

	// ==========================================
	// Puzzle Generation
	// ==========================================

	/**
	 * How puzzles are generated for this game
	 * - 'seed': Deterministic from seed (infinite, reproducible) - no AI needed
	 * - 'llm': Uses LLM to generate (requires semantic understanding) - NO fallback
	 */
	generationStrategy: PuzzleGenerationStrategy

	// ==========================================
	// Game Lifecycle (optional)
	// ==========================================

	/**
	 * When the game launched (for archive puzzle number calculation)
	 * If not provided, defaults to 2024-01-01
	 */
	launchDate?: Date

	// ==========================================
	// Display Customization (optional)
	// ==========================================

	/**
	 * Check if the game result qualifies as a "perfect" game
	 * Used for special celebration/display in result cards, stats, leaderboards
	 * If not provided, no "perfect game" badge is shown
	 */
	isPerfectGame?: (stats: GameCompletionStats) => boolean

	/**
	 * Format score for display in UI (e.g., "3/6" for Wordle, "2 mistakes" for Connections)
	 * Used in daily completion summaries and leaderboards
	 * If not provided, shows raw score or nothing
	 *
	 * @param stats - Game completion stats including status, attempts, score, etc.
	 * @returns Formatted score string for display
	 */
	formatScoreDisplay?: (stats: GameShareStats) => string

	/**
	 * Compare two game sessions for percentile ranking
	 * Return positive if a is better than b, negative if worse, 0 if equal
	 * If not provided, uses default comparison (higher score = better)
	 *
	 * @param a - First session stats
	 * @param b - Second session stats
	 * @returns Comparison result (positive = a is better)
	 */
	compareForPercentile?: (a: GameCompletionStats, b: GameCompletionStats) => number

	/**
	 * Format custom share text for this game
	 * If not provided, uses default share text format
	 */
	formatShareText?: (stats: GameShareStats) => string

	// ==========================================
	// Share Text Customization (optional)
	// ==========================================

	/**
	 * Get performance emoji for share text
	 * If not provided, uses generic emoji
	 */
	getShareEmoji?: (stats: GameShareStats) => string

	/**
	 * Get victory/loss message for share text
	 * If not provided, uses generic message
	 */
	getShareMessage?: (stats: GameShareStats) => string

	/**
	 * Get result string for share text (e.g., "3/6" for Wordle)
	 * If not provided, returns empty string
	 */
	getResultString?: (stats: GameShareStats) => string

	/**
	 * Get challenge message for share text
	 * If not provided, uses generic challenge
	 */
	getChallengeMessage?: (stats: GameShareStats) => string
}

// ==========================================
// Game Registry Type
// ==========================================

/**
 * The registry's opaque view of a registered config.
 *
 * A game is resolved by a runtime slug, so its payload types cannot be known
 * here: they are `unknown` at this boundary, and each module narrows the data
 * it produced itself. The concrete signatures stay on the per-game configs.
 */
export type RegisteredGameConfig = GameConfig<unknown, unknown, unknown, unknown>

/**
 * Registry of all available games: metadata plus the opaque payload handlers.
 */
export type GameRegistry = Record<string, RegisteredGameConfig>
