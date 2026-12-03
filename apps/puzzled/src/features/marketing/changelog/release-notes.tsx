/** @jsxImportSource solid-js */
import { createSignal, For, onCleanup, onMount } from 'solid-js'
import type { ChangelogNotes } from '../lib/changelog'

export function ReleaseNotes(props: { notes: ChangelogNotes; gamesHref: string }) {
	const [active, setActive] = createSignal(props.notes.releases[0]?.date)
	const stories = new Map<string, HTMLElement>()
	let timeline: HTMLElement | undefined

	onMount(() => {
		const desktop = matchMedia('(min-width: 1024px)')
		let frame = 0
		const update = () => {
			cancelAnimationFrame(frame)
			if (!desktop.matches) return
			frame = requestAnimationFrame(() => {
				const readingLine = (timeline?.getBoundingClientRect().top ?? 96) + 24
				let current = props.notes.releases[0]?.date
				for (const release of props.notes.releases) {
					const story = stories.get(release.date)
					if (story && story.getBoundingClientRect().top <= readingLine) current = release.date
				}
				setActive(current)
			})
		}
		window.addEventListener('scroll', update, { capture: true, passive: true })
		window.addEventListener('resize', update)
		update()
		onCleanup(() => {
			cancelAnimationFrame(frame)
			window.removeEventListener('scroll', update, true)
			window.removeEventListener('resize', update)
		})
	})

	return (
		<div class="mx-auto w-full max-w-[1120px] px-5 pb-20 md:px-8 md:pb-28 lg:px-12">
			<header class="border-b border-hairline pt-10 pb-7 md:pt-12 md:pb-8">
				<div aria-hidden="true" class="mb-5 grid w-fit grid-cols-3 gap-[3px] md:mb-6">
					<span class="size-2 rounded-[2px] bg-accent-warm" />
					<span class="size-2 rounded-[2px] bg-accent-warm" />
					<span class="size-2 rounded-[2px] border border-current text-muted-foreground" />
					<span class="size-2 rounded-[2px] border border-current text-muted-foreground" />
					<span class="size-2 rounded-[2px] bg-accent-warm" />
					<span class="size-2 rounded-[2px] bg-accent-warm" />
				</div>
				<h1 class="font-display text-[clamp(2.75rem,6vw,5rem)] leading-[1.05] font-semibold tracking-tight text-balance">
					{props.notes.title}
				</h1>
				<p class="mt-3 max-w-[52ch] text-lg leading-relaxed text-pretty text-muted-foreground md:text-xl">
					{props.notes.intro}
				</p>
				<StoryLink href={props.gamesHref}>{props.notes.gamesLink}</StoryLink>
			</header>
			<div class="grid grid-cols-1 gap-10 pt-9 lg:grid-cols-[minmax(0,720px)_minmax(0,240px)] lg:gap-16 lg:pt-9">
				<nav
					ref={timeline}
					aria-label={props.notes.timeline}
					class="sticky top-24 col-start-2 row-start-1 hidden max-h-[calc(100dvh-8rem)] self-start overflow-y-auto lg:block"
				>
					<p class="mb-4 pl-4 text-sm font-bold">{props.notes.timeline}</p>
					<ol>
						<For each={props.notes.releases}>
							{(release) => (
								<li>
									<a
										href={`#${release.date}`}
										rel="external"
										aria-current={active() === release.date ? 'location' : undefined}
										class="group block border-l border-hairline py-2.5 pr-2 pl-4 hover:border-accent-warm focus-visible:outline-offset-[-2px] aria-[current=location]:border-accent-warm"
									>
										<time dateTime={release.date} class="block text-sm leading-snug font-semibold">
											{release.dateLabel}
										</time>
										<span class="mt-1 block text-[13px] leading-snug text-muted-foreground group-hover:text-foreground group-aria-[current=location]:text-foreground">
											{release.title}
										</span>
									</a>
								</li>
							)}
						</For>
					</ol>
				</nav>
				<div class="min-w-0 space-y-16 lg:col-start-1 lg:row-start-1 lg:space-y-24">
					<For each={props.notes.releases}>
						{(release, index) => (
							<article
								ref={(element) => stories.set(release.date, element)}
								id={release.date}
								aria-labelledby={`story-${release.date}`}
								tabIndex={-1}
								class="scroll-mt-24"
							>
								<time
									dateTime={release.date}
									class="tnum text-sm font-semibold text-muted-foreground"
								>
									{release.dateLabel}
								</time>
								<h2
									id={`story-${release.date}`}
									class="mt-2 mb-4 font-display text-2xl leading-tight font-semibold tracking-tight text-balance md:mb-5 md:text-[2rem]"
								>
									{release.title}
								</h2>
								<img
									src={release.hero.src}
									alt={release.hero.alt}
									width={1600}
									height={900}
									fetchpriority={index() === 0 ? 'high' : undefined}
									loading={index() === 0 ? 'eager' : 'lazy'}
									class="aspect-video w-full rounded-[20px] border border-hairline object-cover"
								/>
								<div class="mt-5 max-w-[68ch] space-y-3 text-base leading-relaxed text-pretty md:text-[17px]">
									<For each={release.paragraphs}>{(paragraph) => <p>{paragraph}</p>}</For>
								</div>
								<StoryLink href={release.cta.href}>{release.cta.label}</StoryLink>
							</article>
						)}
					</For>
				</div>
			</div>
		</div>
	)
}

function StoryLink(props: { href: string; children: string }) {
	return (
		<a
			href={props.href}
			class="mt-2 inline-flex min-h-11 items-center gap-2 font-semibold underline decoration-accent-warm decoration-2 underline-offset-4 hover:decoration-current"
		>
			{props.children} <span aria-hidden="true">→</span>
		</a>
	)
}
