import { catalogueResponse } from '@/features/cross-promo/lib/catalogue-server'

export function GET() {
	return catalogueResponse()
}
