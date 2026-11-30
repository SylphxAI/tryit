import { Code, ConnectError } from '@connectrpc/connect'

// Progress is a read. Retry once on transport/5xx errors, never on a refusal.
export async function readTodayProgress<T>(read: (timeoutMs: number) => Promise<T>): Promise<T> {
	try {
		return await read(700)
	} catch (error) {
		const code = ConnectError.from(error).code
		if (
			code !== Code.Unavailable &&
			code !== Code.Internal &&
			code !== Code.DeadlineExceeded &&
			code !== Code.Unknown
		) {
			throw error
		}
		return read(1000)
	}
}
