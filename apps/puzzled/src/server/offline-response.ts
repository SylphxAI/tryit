import { defaultLocale, type Locale, locales } from '@/lib/i18n/config'

const english = [
	"You're offline",
	'Tryit needs an internet connection to load puzzles and save finishes. Reconnect, then try again.',
	'Try again',
] as const
const copy = {
	'en-US': english,
	'en-GB': english,
	es: [
		'Sin conexión',
		'Tryit necesita una conexión a internet para cargar los puzles y guardar tus partidas. Vuelve a conectarte e inténtalo de nuevo.',
		'Volver a intentar',
	],
	ja: [
		'オフラインです',
		'パズルの読み込みやプレイ結果の保存にはインターネット接続が必要です。再接続してから、もう一度お試しください。',
		'もう一度試す',
	],
	'pt-BR': [
		'Você está sem conexão',
		'O Tryit precisa de internet para carregar os desafios e salvar suas partidas. Reconecte-se e tente de novo.',
		'Tentar novamente',
	],
	'zh-CN': ['你已离线', 'Tryit 需要联网才能加载谜题和保存成绩。请重新连接网络后再试。', '重试'],
	'zh-HK': ['你而家離線', 'Tryit 需要連線先可以載入謎題同儲存成績。請重新連線再試。', '再試一次'],
	'zh-TW': [
		'你目前離線',
		'Tryit 需要網路連線才能載入謎題和儲存成績。請重新連線後再試一次。',
		'再試一次',
	],
} satisfies Record<Locale, readonly [title: string, body: string, retry: string]>

const transientEnglish = ['Couldn’t load this page', 'Try again in a moment.'] as const
const transientCopy = {
	'en-US': transientEnglish,
	'en-GB': transientEnglish,
	es: ['No se pudo cargar esta página', 'Vuelve a intentarlo en unos momentos.'],
	ja: ['ページを読み込めませんでした', '少し待ってから、もう一度お試しください。'],
	'pt-BR': ['Não foi possível carregar esta página', 'Tente novamente em instantes.'],
	'zh-CN': ['无法加载此页面', '请稍后重试。'],
	'zh-HK': ['未能載入呢個頁面', '等一陣再試。'],
	'zh-TW': ['無法載入這個頁面', '請稍後再試一次。'],
} satisfies Record<Locale, readonly [title: string, body: string]>

function document(locale: Locale, transient = false) {
	const [title, body] = transient ? transientCopy[locale] : copy[locale]
	const retry = copy[locale][2]
	return `<!doctype html><html lang="${locale}"><head><meta charSet="utf-8"/><meta name="viewport" content="width=device-width, initial-scale=1"/><meta name="robots" content="noindex"/><title>${title} · Tryit</title><style>
:root { color-scheme: light dark;
 --paper: #F7F4EE; --ink: #1A1712;
 --muted: #5F584C; --border: #E4DED2;
 --focus: #2458D6;
}
@media (prefers-color-scheme: dark) { :root {
 --paper: #121110; --ink: #F2EEE6;
 --muted: #AAA396; --border: #2F2C27;
 --focus: #7EA6FF;
} }
* { box-sizing: border-box; }
body { margin: 0; background: var(--paper); color: var(--ink);
 font-family: Figtree,-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif; line-height: 1.6; }
main { min-height: 100svh; display: grid; place-content: center;
 padding: 32px 24px; max-width: 480px; margin: auto; }
header { display: flex; align-items: center; gap: 12px; padding-bottom: 32px;
 border-bottom: 1px solid var(--border); }
h1 { font-family: Bricolage Grotesque,sans-serif;
 font-size: clamp(32px, 8vw, 44px); line-height: 1.15; margin: 32px 0 16px; }
p { color: var(--muted); margin: 0 0 24px; }
a { display: inline-flex; justify-content: center; align-items: center;
 min-height: 48px; padding: 12px 24px; border-radius: 999px;
 background: var(--ink); color: var(--paper); text-decoration: none; font-weight: 600; }
a:focus-visible { outline: 2px solid var(--focus); outline-offset: 4px; }
a:hover { opacity: .9; }
</style></head><body><main><header><svg viewBox="0 0 64 64" width="40" height="40" class="shrink-0" aria-hidden="false" role="img" aria-label="Tryit"><rect width="64" height="64" rx="14" fill="var(--color-primary, #1a1712)"></rect><rect x="8.5" y="8.5" width="14" height="14" rx="3.2" fill="var(--color-primary-foreground, #fbf9f4)"></rect><rect x="25" y="8.5" width="14" height="14" rx="3.2" fill="var(--color-primary-foreground, #fbf9f4)"></rect><rect x="41.5" y="8.5" width="14" height="14" rx="3.2" fill="var(--color-primary-foreground, #fbf9f4)"></rect><rect x="25" y="25" width="14" height="14" rx="3.2" fill="var(--color-primary-foreground, #fbf9f4)"></rect><rect x="25" y="41.5" width="14" height="14" rx="3.2" fill="#F4B42A"></rect></svg><svg viewBox="29.4286 -1433 4141.5714 1922" height="24" width="52" class="shrink-0" aria-hidden="true"><path d="M272 -1400H998Q1027 -1400 1048.5 -1408.5Q1070 -1417 1087.5 -1425.0Q1105 -1433 1120 -1433Q1145 -1433 1157.5 -1419.0Q1170 -1405 1178 -1370L1239 -1048Q1245 -1024 1237.0 -1008.5Q1229 -993 1211 -989Q1195 -986 1181.5 -993.0Q1168 -1000 1159 -1022Q1109 -1145 1069.0 -1207.5Q1029 -1270 989.0 -1292.0Q949 -1314 903 -1314H784V-150Q784 -128 795.0 -116.0Q806 -104 830 -97L899 -84Q932 -71 932 -40Q932 0 886 0H386Q364 0 352.0 -10.5Q340 -21 340 -40Q340 -71 373 -84L442 -97Q466 -104 476.5 -116.0Q487 -128 487 -150V-1314H365Q320 -1314 281.5 -1290.5Q243 -1267 202.5 -1204.0Q162 -1141 112 -1022Q104 -1000 90.5 -993.0Q77 -986 60 -989Q42 -993 34.0 -1008.5Q26 -1024 32 -1048L93 -1370Q101 -1405 114.0 -1419.0Q127 -1433 150 -1433Q166 -1433 183.0 -1425.0Q200 -1417 221.5 -1408.5Q243 -1400 272 -1400ZM1640 -498Q1640 -634 1677.0 -724.5Q1714 -815 1773.5 -859.5Q1833 -904 1903 -904Q1982 -904 2025.5 -854.5Q2069 -805 2069 -709Q2069 -626 2033.5 -586.0Q1998 -546 1944 -546Q1889 -546 1862.0 -574.0Q1835 -602 1834 -656V-689Q1833 -718 1821.5 -733.0Q1810 -748 1783 -748Q1752 -748 1725.0 -720.5Q1698 -693 1681.5 -638.0Q1665 -583 1665 -501ZM1657 -853 1665 -593V-139Q1665 -114 1674.0 -100.0Q1683 -86 1704 -82L1784 -70Q1802 -67 1809.5 -57.5Q1817 -48 1817 -34Q1817 -19 1807.0 -9.5Q1797 0 1778 0H1351Q1333 0 1322.5 -9.0Q1312 -18 1312 -34Q1312 -47 1319.0 -55.5Q1326 -64 1339 -70L1377 -79Q1393 -85 1399.5 -96.5Q1406 -108 1406 -134V-704Q1406 -724 1400.5 -733.5Q1395 -743 1382 -747L1331 -749Q1318 -754 1312.5 -761.5Q1307 -769 1307 -780Q1307 -793 1315.0 -802.5Q1323 -812 1343 -819L1565 -883Q1587 -892 1601.0 -895.0Q1615 -898 1625 -898Q1639 -898 1647.0 -888.0Q1655 -878 1657 -853ZM2687 -178 2544 110 2197 -706Q2177 -754 2156.0 -778.0Q2135 -802 2101 -812Q2085 -820 2079.5 -828.0Q2074 -836 2074 -847Q2074 -865 2084.5 -874.5Q2095 -884 2112 -884H2533Q2550 -884 2559.5 -875.0Q2569 -866 2569 -850Q2569 -836 2562.0 -829.0Q2555 -822 2540 -815L2494 -805Q2468 -797 2461.5 -774.5Q2455 -752 2471 -714ZM2490 208 2572 3 2609 -79 2845 -701Q2862 -746 2853.5 -769.5Q2845 -793 2812 -804L2770 -815Q2755 -821 2749.0 -828.5Q2743 -836 2743 -849Q2743 -866 2753.0 -875.0Q2763 -884 2781 -884H3020Q3038 -884 3048.0 -875.0Q3058 -866 3058 -850Q3058 -838 3052.5 -830.5Q3047 -823 3033 -815Q2990 -802 2968.0 -779.0Q2946 -756 2924 -700L2568 206Q2527 309 2491.5 371.0Q2456 433 2412.0 461.0Q2368 489 2300 489Q2204 489 2147.5 432.5Q2091 376 2091 293Q2091 236 2119.0 204.0Q2147 172 2193 172Q2230 172 2254.0 193.5Q2278 215 2296 266L2311 308Q2320 342 2335.0 361.0Q2350 380 2374 380Q2394 380 2412.0 361.5Q2430 343 2449.0 304.0Q2468 265 2490 208ZM3434 -860V-136Q3434 -109 3441.0 -97.0Q3448 -85 3463 -79L3502 -70Q3515 -64 3521.0 -55.5Q3527 -47 3527 -34Q3527 -18 3517.0 -9.0Q3507 0 3490 0H3119Q3101 0 3091.0 -9.0Q3081 -18 3081 -34Q3081 -46 3087.5 -54.5Q3094 -63 3106 -70L3146 -79Q3162 -85 3168.5 -97.0Q3175 -109 3175 -136V-702Q3175 -722 3169.5 -731.0Q3164 -740 3150 -744L3101 -746Q3088 -751 3082.0 -758.5Q3076 -766 3076 -777Q3076 -791 3084.5 -799.5Q3093 -808 3112 -816L3331 -885Q3357 -895 3371.0 -898.0Q3385 -901 3397 -901Q3415 -901 3424.5 -890.0Q3434 -879 3434 -860ZM3297 -1025Q3225 -1025 3181.5 -1068.0Q3138 -1111 3138 -1178Q3138 -1244 3181.5 -1287.0Q3225 -1330 3297 -1330Q3368 -1330 3412.0 -1287.0Q3456 -1244 3456 -1178Q3456 -1111 3412.0 -1068.0Q3368 -1025 3297 -1025ZM3640 -797 3580 -810Q3564 -816 3559.0 -825.5Q3554 -835 3554 -848Q3554 -864 3565.0 -874.0Q3576 -884 3594 -884H3656Q3668 -884 3677.0 -891.0Q3686 -898 3698 -916L3825 -1066Q3839 -1084 3854.0 -1094.0Q3869 -1104 3885 -1104Q3901 -1104 3911.5 -1093.5Q3922 -1083 3922 -1060V-267Q3922 -198 3948.5 -163.0Q3975 -128 4024 -128Q4048 -128 4066.0 -136.5Q4084 -145 4098.5 -159.0Q4113 -173 4124.5 -188.5Q4136 -204 4147 -218Q4156 -221 4162.5 -214.0Q4169 -207 4168 -189Q4160 -128 4128.0 -81.0Q4096 -34 4043.5 -7.5Q3991 19 3920 19Q3797 19 3732.0 -42.0Q3667 -103 3667 -232V-750Q3667 -770 3662.0 -781.0Q3657 -792 3640 -797ZM3831 -802 3834 -884H4133Q4151 -884 4161.0 -876.5Q4171 -869 4171 -853Q4171 -831 4151.5 -816.5Q4132 -802 4089 -802Z" fill="currentColor"></path></svg></header><h1>${title}</h1><p>${body}</p><a href="">${retry}</a></main></body></html>`
}

// The worker only caches this public, scriptless fallback, never visited pages.
const bundle = {
	...Object.fromEntries(locales.map((locale) => [locale.toLowerCase(), document(locale)])),
	transient: Object.fromEntries(
		locales.map((locale) => [locale.toLowerCase(), document(locale, true)]),
	),
}

export function offlineResponse(request: Request) {
	if (new URL(request.url).searchParams.get('format') === 'bundle') return Response.json(bundle)
	return new Response(document(defaultLocale), {
		headers: { 'Content-Type': 'text/html; charset=utf-8' },
	})
}
