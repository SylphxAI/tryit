export type AutoFreezeOutcome = { enabled: boolean; failed: boolean }

/**
 * Persist the inverse of the last confirmed state. The result reconciles an
 * optimistic switch with the server, or restores the previous state on failure.
 */
export async function requestAutoFreeze(
	current: boolean,
	save: (enabled: boolean) => Promise<boolean>,
): Promise<AutoFreezeOutcome> {
	try {
		return { enabled: await save(!current), failed: false }
	} catch {
		return { enabled: current, failed: true }
	}
}
