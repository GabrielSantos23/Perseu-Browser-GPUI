// Every string the site says, in English. `pt-br.ts` has the same keys.
// Keys are grouped by where they appear. Placeholders in {braces} are filled
// by `t()`; a string with HTML in it is put in the page with set:html.

export const en = {
  // In more than one place
  "common.beta": "Beta",
  "common.download": "Download",
  "common.github": "GitHub",
  "common.privacy": "Privacy",
  "common.support": "Support",
  "common.changelog": "Changelog",
  "common.language": "Language",
  "common.toPortuguese": "Português",
  "common.toPortugueseAria": "Ver o site em português",
  "common.toEnglish": "English",
  "common.toEnglishAria": "View the site in English",
  "common.notReleased": "Not released yet",

  // The head of the front page
  "home.title": "Perseus Browser · The fast, quiet browser",
  "home.description":
    "Perseus is the fast, quiet browser: Spaces, a sidebar and a command bar, with the web in the middle. Native, open source, and built on Chromium.",
  "home.hero.title": "The fast, quiet browser",
  "home.demo.aria": "A demo of Perseus you can click around in",
  "home.demo.note": '<a href="#download">Try out the real Perseus</a>, it’s faster.',
  "home.demo.noscript":
    "The demo needs JavaScript. Without it: picture a sidebar of tabs on the left, a page on the right, and nothing else.",
  "home.features.title": "What it does best",
  "home.features.subtitle": 'And if you miss something, <a href="{github}">you can build it</a>.',
  "home.bench.title": "How it performs",
  "home.bench.sample": "Sample numbers, not measured yet",
  "home.known.title": "Known issues",
  "home.known.intro": "Perseus is a beta. This is what it doesn’t do yet.",
  "home.known.1": "No passkeys, and no signing in with Windows Hello.",
  "home.known.2": "No password generator.",
  "home.known.3": "A site’s notifications only arrive while its tab is open. There are no push notifications.",
  "home.known.4": "It needs {requires}.",
  "home.known.5":
    'Found something else? Choose Help › Send Feedback in Perseus, or open an issue on <a href="{support}">GitHub</a>.',
  "home.closing.title": "Get Perseus",
  "home.closing.free": "Free and open source.",
  "home.closing.requires": "Windows 10 or later.",
  "home.closing.download": "Download for Windows",

  // The features grid
  "feature.spaces.title": "Spaces",
  "feature.spaces.body":
    "One for work, one for home, one for the thing you build at night. Each has its own tabs and its own colors, and can keep its own sign-ins.",
  "feature.bar.title": "One bar for everything",
  "feature.bar.body":
    "Ctrl+T, then type. It searches the web, jumps to a tab you already have open, runs a command, or does the sum.",
  "feature.split.title": "Split View",
  "feature.split.body": "Drag a tab onto a side of the page. Drag the gap to give one more room.",
  "feature.peek.title": "Peek",
  "feature.peek.body": "Shift-click a link and it opens in a little window over the page. Keep it, or let it go.",
  "feature.ext.title": "Your Chrome extensions",
  "feature.ext.body": "Install them straight from the Chrome Web Store. Each space can have its own set.",
  "feature.bento.answer": "Answer",
  "feature.bento.switch": "Switch to Tab",
  "feature.bento.search": "Search",

  // The peeking tile's little page
  "peek.title": "This is Perseus.",
  "peek.body":
    "The real one is a Windows app. Shift-click a link, like <u>the privacy page</u>, and it opens in a little window over the page. Keep it as a tab, or let it go.",
  "peek.host": "browsewithorbit.com/privacy",
  "peek.page.title": "Privacy",
  "peek.page.body": "What Perseus keeps on your PC, and the few things it sends.",
  "peek.page.strong": "No ads, and no account needed.",
  "peek.page.after":
    "Your browsing stays on your PC. The one thing we count is how many people use Perseus, anonymously.",

  // The benchmarks
  "bench.launch.name": "Launch",
  "bench.launch.what": "From starting the app to its window being on screen.",
  "bench.rest.name": "Memory at rest",
  "bench.rest.what": "The whole browser with one small page open, left alone.",
  "bench.ten.name": "Ten sites",
  "bench.ten.what": "What the same ten sites add once they are open and settled.",

  // The demo, drawn by scripts/demo.js
  "demo.tab.welcome": "Welcome to Perseus",
  "demo.tab.privacy": "Privacy · Perseus",
  "demo.address.placeholder": "Search or enter address",
  "demo.address.aria": "Search or enter address",
  "demo.command.aria": "Command bar",
  "demo.command.placeholder": "Search or Enter URL...",
  "demo.newTab": "New Tab",
  "demo.empty": "Nothing open here yet. Click New Tab.",
  "demo.clearToday": "↓ Clear",
  "demo.clearToday.title": "Clear Today’s Tabs",
  "demo.space.work": "Work",
  "demo.space.home": "Home",
  "demo.space.project": "Side project",
  "demo.space.new": "New Space",
  "demo.space.name": "Space {number}",
  "demo.space.aria": "{name} space",
  "demo.command.split": "Split View",
  "demo.command.split.hint": "two side by side columns",
  "demo.command.sidebar": "Toggle Sidebar",
  "demo.command.sidebar.hint": "hide show",
  "demo.command.nextSpace": "Next Space",
  "demo.command.previousSpace": "Previous Space",
  "demo.command.newSpace": "New Space",
  "demo.command.pin": "Pin Tab",
  "demo.command.pin.hint": "unpin",
  "demo.command.duplicate": "Duplicate Tab",
  "demo.command.duplicate.hint": "copy clone",
  "demo.command.close": "Close Tab",
  "demo.command.reopen": "Reopen Closed Tab",
  "demo.command.reopen.hint": "undo restore",
  "demo.command.reload": "Reload",
  "demo.command.reload.hint": "refresh",
  "demo.command.nextTab": "Next Tab",
  "demo.command.previousTab": "Previous Tab",
  "demo.command.clearToday": "Clear Today",
  "demo.command.clearToday.hint": "unpinned tabs",
  "demo.result.switch": "Switch to Tab",
  "demo.result.answer": "Answer",
  "demo.result.open": "Open",
  "demo.result.searchWikipedia": "Search Wikipedia",
  "demo.button.toggleSidebar": "Toggle Sidebar",
  "demo.button.back": "Back",
  "demo.button.forward": "Forward",
  "demo.button.reload": "Reload",
  "demo.button.extensions": "Extensions",
  "demo.button.closeTab": "Close Tab",
  "demo.button.openAsTab": "Open as a Tab",
  "demo.button.close": "Close",
  "demo.unknown.title": "{host} may not show up here.",
  "demo.unknown.body":
    "Most sites refuse to be shown inside another page, and this demo is a page. The real Perseus is a browser, and opens anything.",
  "demo.unknown.try": "Try it anyway",
  "demo.unknown.open": "Open it in a new tab",
  "demo.welcome.title": "This is Perseus. Well, a sketch of it.",
  "demo.welcome.lead":
    "The real one is a Windows app. This window is drawn in the page you are reading, but what is in its tabs is not: each one is the site itself, loaded as you open it. Scroll them, click around.",
  "demo.welcome.spaces":
    "Click the icons at the bottom of the sidebar. Each space has its own tabs and colors.",
  "demo.welcome.commandBar":
    "Click the address field or New Tab, then type a tab’s name, a command like “split”, an address, or a sum like ",
  "demo.welcome.peek.before": "Shift-click a link, like ",
  "demo.welcome.peek.link": "the privacy page",
  "demo.welcome.peek.after": ", and it opens in a little window over the page.",
  "demo.welcome.split": "Two pages side by side. Drag the gap between them.",
  "demo.welcome.sidebar": "Hide it for the whole page, and bring it back from the left edge.",

  "demo.welcome.row.commandBar": "Command bar",
  "demo.welcome.row.sidebar": "Sidebar",
  "demo.peek.hint": "Shift-click to peek",

  // Changelog
  "changelog.title": "Changelog",
  "changelog.description": "What changed in Perseus, version by version.",
  "changelog.lede":
    "What changed in Perseus, version by version, newest first. Perseus updates itself, so the version at the top is the one you have once it restarts.",
  "changelog.unreleased": "Not released yet",

  // Privacy
  "privacy.title": "Privacy",
  "privacy.description": "What Perseus keeps on your PC, and the few things it sends.",
  "privacy.lede":
    "Perseus has no ads, and works without an account. Your browsing stays on your PC, unless you sign in to sync it, and then it leaves encrypted. Only if you say yes, it shares anonymous usage and crash reports, and never the sites you visit or what you type.",
  "privacy.updated": "Last updated 21 December 2026",
  "privacy.who.title": "Who to ask",
  "privacy.who.body":
    'Perseus is free and open source. The Perseus project is responsible for the little data described here. Questions go to <a href="mailto:{email}">{email}</a>.',
  "privacy.local.title": "What stays on your PC",
  "privacy.local.p1":
    "Your history, open tabs, Spaces, pinned tabs, cookies, saved passwords, addresses, cards, downloads, site permissions and settings are stored on your PC, in <code>%LOCALAPPDATA%\\Perseus Shell</code> (or <code>%LOCALAPPDATA%\\Perseus\\User Data</code> if you came from an early version). Saved passwords, addresses and cards are encrypted with a key tied to your Windows account. Nothing of this is sent to us unless you sign in and sync, described next.",
  "privacy.local.p2":
    "Your highlights, their notes and your snoozed tabs stay there too, and are not synced. If you turn on “Search what pages say”, Perseus also keeps the text of the pages you open, so History can find them. It is off to begin with, is never sent or synced, and is deleted when you turn it off or clear your browsing data. Highlights stay until you remove them.",
  "privacy.local.p2b":
    "You can delete it under Settings, Clear browsing data, or by deleting that folder. Private windows keep their cookies and history in memory only, and forget them when they close.",
  "privacy.local.p3":
    "When you import from another browser, Perseus reads that browser’s bookmarks, history and list of extensions from its folder on your PC. It does not read that browser’s passwords or cookies. What it brings over stays on your PC like the rest.",
  "privacy.account.title": "Accounts and sync",
  "privacy.account.p1":
    "An account is optional. If you make one, we keep your email address, the name on your card, your member number and when you joined. We email you a code to sign in. Accounts are kept for us by <a href=\"https://supabase.com\">Supabase</a>.",
  "privacy.account.p2":
    "While you are signed in and sync is on, your history, bookmarks, list of extensions, settings, spaces and open tabs are kept there too, and your passwords only if you turn that on. They are encrypted on your PC with a recovery code that only your computers have, so neither we nor Supabase can read them. Versions up to 0.1.45 synced history, bookmarks and extensions without this encryption; that copy is deleted the first time a newer version syncs. You can turn sync off in Settings, Your account. To have your account and what it synced deleted, write to us.",
  "privacy.usage.title": "Usage",
  "privacy.usage.p1":
    'Perseus asks during setup whether it may share anonymous usage. Nothing is sent unless you switch it on. If you used Perseus before version 0.1.34, it was switched on for you, and Perseus told you once, with a button to turn it off. While it is on, Perseus sends:',
  "privacy.usage.active": '<strong><code>active</code></strong>, at most once a day while Perseus is running, so we know how many people use it and keep using it.',
  "privacy.usage.counts": '<strong><code>usage</code></strong>: how many times each command, setting and part of the interface was used, by its name, such as <code>command:pip</code> or <code>setting:theme=dark</code>. Never what you typed, searched or visited, and never a setting’s value unless it is a short word like <code>dark</code> or <code>1</code>.',
  "privacy.usage.health": '<strong><code>started</code></strong>, <strong><code>memory</code></strong>, <strong><code>updated</code></strong> and script errors: how long the window took to open and the computer’s graphics cards (their model, video memory and how many screens each drives), how much memory Perseus holds and in how many processes, which version an update came from and whether it went well, and where in the interface’s code an error happened, with any address or file path taken out.',
  "privacy.usage.p2":
    "Each carries Perseus’s version, Windows’s version and a random ID made on your PC when you switched this on. The ID says nothing about you or your PC; it only lets us tell one install from another, to count people rather than signals. Two more fields tell PostHog not to make a profile of it and not to work out a location. Nothing is ever sent from a private window.",
  "privacy.usage.p3":
    'The signals go to <a href="https://posthog.com">PostHog</a>, on its EU cloud, which processes them for us as our processor. Like any request on the internet, they come from your IP address. We don’t keep it: PostHog is set to discard it. PostHog keeps the signals for {months} months, and then deletes them.',
  "privacy.usage.p4":
    'For those who switched it on, we send them on the basis of your consent (Article 6(1)(a) of the GDPR); for those who used Perseus before 0.1.34 and kept it on, on our legitimate interest in knowing how Perseus is used so we can improve it (Article 6(1)(f)). Either way you can turn it off at any time in Settings, Privacy, and from then on nothing more is sent; what is waiting to be sent is dropped. Perseus also sends nothing if <code>DO_NOT_TRACK=1</code> is set. Builds of Perseus made from the source code send nothing either: only official releases have the key it takes.',
  "privacy.usage.code":
    'The code that sends all of this is <a href="{github}/blob/main/shell/src/telemetry.rs">shell/src/telemetry.rs</a>.',
  "privacy.crash.title": "Crash reports",
  "privacy.crash.p1":
    "Crash reports are a switch of their own, also off until you turn it on, during setup or in Settings, Privacy. It counts from the next time Perseus starts.",
  "privacy.crash.p2":
    "When Perseus itself fails, the report says only where in its code: the file and line, and which part of Perseus was running. The message a failure comes with is never sent, because it can quote what Perseus was working on. It goes to PostHog like the usage signals, and is kept as long.",
  "privacy.crash.p3":
    'When Chromium, the engine inside Perseus, crashes, it writes a crash report (a minidump) and sends it to <a href="https://sentry.io">Sentry</a>, which processes it for us. A minidump holds the code that was running and a small part of the crashed process’s memory, which can include fragments of the page that process showed. We use it only to find and fix the crash, and Sentry deletes it after 90 days. At most five are sent a day.',
  "privacy.feedback.title": "Feedback you send",
  "privacy.feedback.body":
    "Send feedback, and the one question Perseus asks after two weeks of use, send only what you write, with the same random ID if usage is on. A bug report also carries this PC’s processor, memory and Windows version and Perseus’s version, as the form says. It goes to PostHog and is kept as long as the rest.",
  "privacy.else.title": "What else Perseus sends, and to whom",
  "privacy.else.intro": "A browser has to talk to the internet. These are the other times Perseus does so on its own:",
  "privacy.else.sites":
    "<strong>Websites you visit</strong> receive what any browser sends them, such as your IP address and the pages you ask for. Their own privacy policies apply.",
  "privacy.else.search":
    "<strong>Your search engine.</strong> What you search for goes to the search engine you chose in Settings (Google unless you change it). Search suggestions are on to begin with: while you type in the command bar, what you have typed so far goes to that search engine, as you type, so it can suggest searches. Perseus doesn’t ask for suggestions in private windows, or for what looks like a web address. You can turn suggestions off in Settings.",
  "privacy.else.ask":
    "<strong>AI assistants.</strong> When you use “Ask about this page”, Perseus puts the text of that page and your question into the message box of the assistant you chose in Settings (ChatGPT unless you change it), on its own site. You press send there. It happens only when you ask, and the assistant’s own privacy policy applies.",
  "privacy.else.ads":
    "<strong>Blocking ads.</strong> If you choose Block Ads while setting Perseus up, it downloads the uBlock Origin Lite extension from Google’s Chrome Web Store servers.",
  "privacy.else.lists":
    "<strong>Dangerous sites.</strong> Perseus downloads public lists of phishing and malware sites from GitLab and checks addresses against them on your PC. The addresses you visit are not sent.",
  "privacy.else.store":
    "<strong>Chrome Web Store.</strong> Extensions you install from the store, or bring over from another browser, are downloaded from Google. While you have any, Perseus asks Google’s update service (<code>clients2.google.com</code>) about every five hours whether there are newer versions. That sends their IDs and version numbers, and the version of Chromium Perseus is built on.",
  "privacy.else.updates":
    "<strong>Perseus updates.</strong> Perseus checks GitHub for a new release on its own, about once a day. The update list, the releases and the installer you download from this site all come from GitHub. So GitHub (part of Microsoft) receives your IP address and a user agent naming Perseus and its version, as with any web request, and nothing else about your PC. GitHub is in the US; what goes there goes under the EU-US Data Privacy Framework. To stop the daily check, turn off automatic updates in Settings.",
  "privacy.else.chromium":
    "<strong>Chromium.</strong> Perseus is built on Chromium, the open-source engine behind Chrome. Some of its features fetch what they need from Google’s servers, for example spell-check dictionaries for the languages you use.",
  "privacy.else.extensions":
    "<strong>Extensions you install</strong> can see and send data according to the permissions you gave them. Their own privacy policies apply.",
  "privacy.site.title": "This website",
  "privacy.site.p1":
    "This site sets no cookies and stores nothing in your browser. It counts visits with PostHog, in its EU region: which page was opened, the site that led to it, the kind of browser and device, its language, screen size and time zone, and whether a download button was pressed. Nothing of what you click or type otherwise, and no recording of the visit.",
  "privacy.site.p2":
    "To tell one visitor from another without a cookie, PostHog’s servers make a code from your IP address, your browser’s name and a secret that is thrown away each day. The code cannot be turned back into the address, the address itself is not kept, and a visit one day cannot be tied to a visit the next. If your browser sends Do Not Track, nothing is counted. The legal basis is our legitimate interest in knowing whether the site is read.",
  "privacy.site.p3":
    "The site is hosted by Vercel, whose servers log IP addresses for a short time to deliver it and protect it from abuse.",
  "privacy.site.p4":
    "The window on the front page shows real websites. When you open one in it, from a tab or the command bar, that site is loaded from its own servers, as in any browser: it receives your IP address, and may set cookies of its own, under its own privacy policy. Until you do, nothing is loaded from any other site, and the visit counts are all that is sent to one.",
  "privacy.email.title": "When you email us",
  "privacy.email.body":
    "We keep your message and address for as long as we need them to answer you and follow up, and no longer than 12 months after the conversation ends, unless the law requires us to keep them longer. The legal basis is our legitimate interest in answering you.",
  "privacy.rights.title": "Your rights",
  "privacy.rights.body":
    'Under the GDPR you can ask us what personal data we hold about you, and ask us to correct or delete it, or to stop using it. Write to <a href="mailto:{email}">{email}</a>. You can also complain to your local data protection authority.',
  "privacy.changes.title": "Changes",
  "privacy.changes.body":
    "If Perseus starts to handle data differently, we will update this page before that version is released, and change the date at the top.",

  // A page that leads nowhere
  "notFound.title": "Nothing here",
  "notFound.description": "This page is not on Perseus’s site.",
  "notFound.lede": "There is no page at this address. It may have moved, or never been.",
  "notFound.back": "Back to the front page",
} as const;

export type TranslationKey = keyof typeof en;
