import { createClient } from '@connectrpc/connect'
import { createConnectTransport } from '@connectrpc/connect-web'
import { FunnelService } from '@/gen/connect/puzzled/v1/funnel_pb'

/** Use the same verified Tryit player ID as checkout, not the Auth subject. */
export async function getSignalMember(signal: AbortSignal): Promise<string> {
	const client = createClient(
		FunnelService,
		createConnectTransport({ baseUrl: window.location.origin }),
	)
	const { memberId } = await client.getSignalMember({}, { timeoutMs: 1500, signal })
	return memberId
}
