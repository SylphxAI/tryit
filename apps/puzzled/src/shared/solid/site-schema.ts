import { getAllGameMetadata } from '@/games/registry'
import { COMPANY_PHONE, CONTACT_EMAIL } from '@/lib/config/app'
import catalogue from '../../../../../config/commercial/catalogue.json'

export function siteSchemaNodes(origin: string) {
	const name = 'Tryit'
	const description = `Daily word, logic and number puzzles. Any 3 of ${getAllGameMetadata().length} puzzles free every day, no account needed.`
	return [
		{
			'@type': 'Organization',
			name,
			description,
			url: origin,
			logo: `${origin}/icons/icon-512.png`,
			parentOrganization: {
				'@type': 'Organization',
				name: catalogue.seller.legal_name,
				url: 'https://sylphx.com',
				identifier: catalogue.seller.company_number,
			},
			contactPoint: {
				'@type': 'ContactPoint',
				email: CONTACT_EMAIL,
				telephone: COMPANY_PHONE.replace(/\s/g, ''),
				contactType: 'customer support',
			},
		},
		{
			'@type': 'WebSite',
			name,
			description,
			url: origin,
			potentialAction: {
				'@type': 'SearchAction',
				target: {
					'@type': 'EntryPoint',
					urlTemplate: `${origin}/games?q={search_term_string}`,
				},
				'query-input': 'required name=search_term_string',
			},
		},
	]
}
