import type { app as Source } from '../pt-BR/app';

export const app: typeof Source = {
  language: {
    label: 'Language',
    description: 'Screens, messages and the agents’ replies. What was already saved stays in the language it was written in.',
    followSystem: (systemLanguage: string) => `Follow Windows (${systemLanguage})`,
    reloading: 'Switching the language...',
    saveFailed: 'Could not switch the language',
  },
  shortcuts: {
    title: 'Keyboard shortcuts',
    newConversation: 'New chat in the same mode (queue or free chat)',
    newFreeChat: 'New free chat',
    openQueue: 'New chat in queue 1 to 9 of the sidebar',
    previousConversation: 'Previous conversation in the list',
    nextConversation: 'Next conversation in the list',
    search: 'Search chats',
    focusComposer: 'Go to the message field',
    runOverview: 'Track runs',
    toggleSidebar: 'Show or hide the sidebar',
    settings: 'Settings',
    shortcuts: 'This list of shortcuts',
    composerHint: 'In the message field: Enter sends and Shift+Enter adds a line break.',
    showAll: 'View keyboard shortcuts',
  },
  updates: {
    sectionTitle: 'Updates',
    disabled: 'Automatic updates only work in the app installed with the installer.',
    idle: 'Orquestra checks for new versions when it opens and every 4 hours.',
    checking: 'Checking for a new version...',
    upToDate: 'You are on the latest version.',
    available: (version: string) => `Downloading version ${version}...`,
    downloading: (version: string, percent: number) => `Downloading version ${version}: ${percent}%`,
    downloaded: (version: string) => `Version ${version} is ready. It takes effect when the app restarts.`,
    problems: {
      noRelease: 'No version has been published to download yet.',
      offline: "Can't reach GitHub right now. Orquestra will try again later.",
      failed: "Couldn't check for updates. Try again later.",
    },
    check: 'Check for updates',
    restart: 'Restart and update',
    /** On the button in the setup header, with the full text in the tooltip. */
    downloadingShort: (percent: number) => `Downloading ${percent}%`,
    readyTitle: (version: string) => `Orquestra ${version} ready`,
    readyMessage: 'Restart to use the new version, or it takes effect when you close the app.',
    later: 'Later',
  },
};
