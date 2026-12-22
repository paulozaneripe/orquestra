import type { runs as Source } from '../pt-BR/runs';

export const runs: typeof Source = {
  removedAgent: 'Removed agent',
  deletedQueue: 'Deleted queue',
  someAgent: 'The agent',
  confirmDelete: 'Confirm deletion',

  steps: {
    plan: 'Plan',
    implementation: 'Implementation',
    test: 'Tests',
    contribution: 'Contribution',
    judgeReview: 'Review',
    judgeDebate: 'Debate',
    verdict: 'Panel verdict',
    delivery: 'Publishing',
    blockerResolution: 'Blocker',
  },
  verdicts: { approved: 'Approved', rejected: 'Rejected' },

  status: {
    running: 'In progress',
    awaitingPlanApproval: 'Plan awaiting approval',
    approved: 'Approved',
    rejected: 'Rejected',
    completed: 'Completed',
    cancelled: 'Cancelled',
    failed: 'Failed',
    delivered: 'Published',
    awaitingBlockerAnswer: 'Blocker awaiting your answer',
    blocked: 'Blocked',
    awaitingStepApproval: 'Result awaiting approval',
    awaitingRecovery: 'Awaiting your decision on the problem',
  },
  awaitingPublication: 'Ready to publish',
  statusText: {
    acting: (name: string) => `${name} working`,
    awaitsYourAnswer: (name: string) => `${name} awaits your answer`,
    awaitsYourApproval: (name: string) => `${name} awaits your approval`,
    awaitsYourDecision: 'The Orchestrator awaits your decision',
  },

  agentProgress: {
    analyzingBlocker: 'analyzing the blocker',
    running: 'running',
    awaitsPlanApproval: 'awaiting plan approval',
    awaitsBlockerAnswer: 'awaiting your answer to the blocker',
    awaitsResultApproval: 'awaiting approval of the result',
    awaitsRecovery: 'awaiting your decision on who redoes it',
    stoppedAtBlocker: 'stopped at a blocker',
    failed: 'failed',
    notReached: 'not reached',
    stopped: 'stopped',
    publicationUnfinished: 'publishing did not finish',
    rejected: 'rejected',
    approved: 'approved',
    completed: 'done',
    sentBlocker: 'sent a blocker',
    rejectedInRound: (round: number) => `rejected in round ${round}`,
    waiting: 'waiting',
    actsOnPublish: 'acts when publishing',
    actsAfterPublication: 'acts after publishing',
    outsideRequest: 'outside this request',
  },

  workCopy: {
    pending: { label: 'Copy pending', tooltip: 'The isolated copy opens when the queue moves past the Planner.' },
    open: { label: 'Copy open', tooltip: 'The agents work in this copy (git worktree), on the task branch.' },
    removed: { label: 'Copy removed', tooltip: 'With no pending changes, the copy was removed; the branch stays in the repository.' },
    keptWithChanges: {
      label: 'Copy kept',
      tooltip: 'The copy stayed because it has uncommitted changes. The next run on this branch continues in it.',
    },
  },

  activityFilters: {
    all: { label: 'All', description: 'All queue conversations.' },
    running: { label: 'Running', description: 'An agent is working right now.' },
    waitingForUser: { label: 'Waiting for you', description: 'Approve the plan or a result, answer a blocker or publish.' },
    done: { label: 'Done', description: 'All agents finished (published, or nothing to publish).' },
    stopped: { label: 'Stopped', description: 'Rejected, blocked, cancelled or failed.' },
  },

  counters: {
    round: (count: number) => `round ${count}`,
    blocker: (count: number) => `blocker ${count}`,
  },

  queueRail: {
    ariaLabel: 'Conversation queue',
    roundTooltip: 'Rounds to redo the work after a rejection',
    blockersTooltip: 'Blockers the Developer sent back',
    openDetails: 'Show queue details',
    closeDetails: 'Hide queue details',
  },

  actionStrip: {
    changeModel: 'Change LLM',
    failedTitle: (name: string) => `${name} failed`,
    failedHint: 'change the LLM if needed, and continue where it stopped',
    planReady: 'Plan ready',
    noRepository: 'no repository',
    repositoriesCount: (count: number) => (count === 1 ? '1 repository' : `${count} repositories`),
    branchesCount: (count: number) => (count === 1 ? '1 branch' : `${count} branches`),
    editBranch: 'Edit the branch and the base',
    editBranchAria: (summary: string) => `Edit the branch and the base: ${summary}`,
    emptyBranch: 'empty branch',
    noLocalFolder: 'no local folder',
    discard: 'Discard',
    blockerTitle: 'Blocker',
    blockerNeedsAnswer: (name: string) => `${name} needs your answer: write below`,
    dismiss: 'End',
    retryTitle: 'Publishing did not finish',
    retryHint: 'publishing again resumes the commit, the push, the MR and the comment',
    approvedTitle: 'Work approved',
    approvedHint: 'review the changes in the copy before publishing',
    deliverTooltip: (asksApproval: boolean) =>
      `The Publisher commits and pushes the branch, opens the MR as a draft and comments on YouTrack (${
        asksApproval ? 'asks for your approval' : 'following the permission mode'
      })`,
    publish: 'Publish',
    publishAgain: 'Publish again',
  },

  overview: {
    panelVotes: (approved: number, rejected: number) => `panel ${approved} to ${rejected}`,
    tokens: (count: string) => `${count} tokens`,
    updated: (date: string) => `updated ${date}`,
    agentsAria: 'Run agents',
    loadError: (error: string) => `Could not read the runs: ${error}`,
    emptyAll: 'Queue conversations show up here as soon as the first run starts.',
    emptyFiltered: 'No conversations in this state.',
    pageSize: (size: number) => `${size} per page`,
    pageSizeAria: 'Runs per page',
    range: (first: number, last: number, total: number) => `${first}–${last} of ${total}`,
  },

  repositories: {
    withoutFolder: 'No local folder and no root folder to clone into: set one in Settings > Repositories.',
    willClone: (path: string) => `Will be cloned into ${path}`,
    openCopy: 'Open the copy in Explorer',
    openCopyAria: (project: string) => `Open the copy of ${project}`,
    branchRequired: 'Enter the branch',
    branchAria: (project: string) => `Branch of ${project}`,
    basePlaceholder: 'Remote default',
    baseAria: (project: string) => `Base branch of ${project}`,
    baseDescription: 'Base, if the branch is new',
  },

  resumeRecipient: {
    after: {
      followQueue: { label: 'Follow the queue', description: 'The following agents act after it.', badge: 'follows the queue' },
      returnToPrevious: {
        label: 'Return to where the queue was',
        description: 'Only it acts; agents that already acted do not act again.',
        badge: 'and returns',
      },
      resolveBlocker: {
        label: 'Resolve the blocker',
        description: 'It acts on your message; then the Developer resumes the implementation.',
        badge: 'resolves the blocker',
      },
    },
    ariaLabel: 'Who gets the message',
    to: (name: string, badge: string) => `To: ${name} · ${badge}`,
    resumesAt: 'The queue resumes at the chosen agent',
    afterAgent: (name: string) => `After ${name}`,
  },

  autoRouting: {
    automatic: 'Automatic',
    automaticDescription: 'The Orchestrator LLM reads the request and picks who handles it.',
    withoutChangingFiles: 'without changing files',
    identifying: 'Finding out who should handle it…',
    chosen: (label: string) => `Automatic choice: ${label}`,
    clarifyTitle: 'Before starting',
    confirmTitle: (label: string) => `Automatic choice: ${label}`,
    confirmDescription: 'This request changes files. Start?',
    start: 'Start',
    failedTitle: "The automatic choice didn't work",
    chooseAgent: 'Choose agent',
    retry: 'Try again',
    cancel: 'Cancel',
  },

  requestScope: {
    newRequest: 'New request',
    wholeQueue: 'Whole queue',
    wholeQueueDescription: 'Every agent of the request, from start to finish.',
    to: (label: string) => `To: ${label}`,
    toAgent: (name: string, badge: string) => `To: ${name} · ${badge}`,
    chooseAgent: 'Or just part of the queue',
    reachOf: (name: string) => `With ${name}`,
    reach: {
      onlyAgent: {
        label: 'Only them',
        description: 'Only they act (with the Planner first if the conversation has nowhere to work yet). No commit or publishing.',
        badge: 'only them',
      },
      upToAgent: {
        label: 'Up to them',
        description: 'The queue runs from the start up to them and stops. No commit or publishing.',
        badge: 'up to them',
      },
    },
  },

  queueFlow: {
    planApprovalLabel: 'Plan approval',
    planApproval: {
      never: {
        label: 'Never request',
        description: (next: string) => `The Planner settles the plan's doubts and moves on to ${next}`,
      },
      whenInDoubt: {
        label: 'Request when in doubt',
        description: (next: string) => `Only waits for you if there are doubts; otherwise, moves on to ${next}`,
      },
      always: {
        label: 'Always request',
        description: (next: string) => `Waits for your OK before moving on to ${next}`,
      },
    },
    planApprovalSentence: {
      never: 'The plan moves on to implementation without your approval',
      whenInDoubt: 'You approve the plan only when it has doubts',
      always: 'You approve the plan before implementation',
    },
    publication: {
      automatic: { label: 'Automatic', description: () => "Doesn't wait for you to start publishing" },
      onClick: {
        label: 'On clicking Publish',
        description: () => 'Waits for your click before publishing',
      },
      approveEachStep: {
        label: 'Approve each step',
        description: (commentsOnTask: boolean) =>
          commentsOnTask ? 'The MR and the comment only go out after your OK' : 'The MR only goes out after your OK',
      },
    },
    publicationNote: (commentsOnTask: boolean) =>
      commentsOnTask
        ? 'Outside "Approve each step", opening the MR and commenting on YouTrack follow the conversation\'s permission mode.'
        : 'Outside "Approve each step", opening the MR follows the conversation\'s permission mode.',
    resultApprovalNote:
      'Applies when the agent finishes well or with doubts; rejections and blockers follow "When something goes wrong". Tool permissions still apply.',
    resultApproval: {
      never: {
        label: 'Never request',
        description: (next: string | null) => (next ? `Goes straight to ${next}, even with doubts` : 'Ends the run, even with doubts'),
      },
      whenInDoubt: {
        label: 'Request when in doubt',
        description: (next: string | null) =>
          next
            ? `Only waits for you if there are doubts; otherwise, moves on to ${next}`
            : 'Only waits for you if there are doubts; otherwise, ends the run',
      },
      always: {
        label: 'Always request',
        description: (next: string | null) =>
          next ? `Waits for your OK before moving on to ${next}` : 'Waits for your OK before ending the run',
      },
    },
    recoveryNote:
      "Applies when an agent rejects or is blocked. When it finishes well or with doubts, each agent's result approval applies.",
    /** What the queue does when something goes wrong: the name and the supporting sentence, with an example. */
    recovery: {
      orchestrator: {
        label: 'Let the Orchestrator handle it',
        description:
          'It reads the reason and picks who redoes the work. E.g.: the Reviewer rejects the architecture and the work goes back to the Planner.',
      },
      askFirst: {
        label: 'Ask before continuing',
        description: 'It suggests who redoes the work and the queue waits for you to decide.',
      },
    },
    unattendedReturns: {
      label: 'How many times to redo without calling you',
      description: 'Counts rejections and blockers in a row. Starts over when you take part.',
      decrease: 'Decrease',
      increase: 'Increase',
      redo: 'Redo',
      youDecide: 'You decide',
    },
  },

  /** Card of the problem the queue awaits ("When something goes wrong"), right below the rejection or the blocker. */
  recoveryDecision: {
    title: 'Waiting for your decision',
    rejected: (name: string) => `${name} rejected.`,
    blocked: (name: string) => `${name} found a blocker.`,
    suggests: (name: string) => `The Orchestrator suggests: ${name}`,
    noSuggestion: 'The Orchestrator suggested no one',
    followSuggestion: (name: string) => `Follow the suggestion (${name})`,
    chooseAnother: 'Pick another agent',
    chooseAgent: 'Pick who redoes it',
    end: 'End',
    hint: (name: string) => `Or write below to guide ${name}.`,
  },

  stepDecision: {
    title: 'Waiting for your decision',
    hint: (name: string) => `${name}'s result only moves on with your OK.`,
    questionHint: (name: string) => `${name} has a question: answer in the card above or write below.`,
    approve: 'Approve result',
    requestAdjustment: 'Request adjustment',
    end: 'End run',
  },

  models: {
    sourceGlobal: 'Global',
    sourceSpecific: 'Specific',
    sourceUseGlobal: 'Use the global',
    modelOf: (name: string) => `LLM of ${name}`,
    changeError: (name: string) => `Could not change the LLM of ${name}`,
    removeJudge: 'Remove judge',
    removeJudgeAria: (index: number, name: string) => `Remove judge ${index} of ${name}`,
    addJudge: 'Add judge',
    judges: 'Judges',
    globalModel: 'Global LLM',
    agentsModels: (count: number) => (count === 1 ? "Agent's LLM" : `LLMs of the ${count} agents`),
    queueAgents: 'Queue agents',
    globalNamed: (label: string) => `Global · ${label}`,
    noEffortAdjust: 'No adjustment',
    chooseModel: 'Choose the LLM',
    effort: 'Effort',
    globalEffortAria: 'Effort of the global LLM',
    effortOf: (name: string) => `Effort of ${name}`,
    withGlobal: (name: string) => `${name} · global`,
    clearModel: 'Clear LLM',
    notDefinedYet: 'Not set yet',
    judgePanelDescription: (maxJudges: number, hasFixedJudge: boolean) =>
      hasFixedJudge
        ? `Up to ${maxJudges} models; the first is the global LLM. Each one reviews the implementation and then they debate until a verdict.`
        : `Up to ${maxJudges} models. Each one reviews the implementation and then they debate until a verdict.`,
    chooseJudges: 'Choose the judge models',
    fixedJudgeTooltip: 'The global LLM is the first judge; change it in Settings › Agents',
    model: 'Model',
    llm: 'LLM',
    globalSummary: (label: string) => `Global LLM, ${label}.`,
    globalNotDefined: 'The global LLM is not set yet: choose it in Settings › Agents or use a specific one.',
  },

  agents: {
    configure: 'Configure agent',
    edit: 'Edit agent',
    missingGlobal: "Set the agents' global LLM to use this queue.",
    missingGlobalAndSpecific: (agents: string) => `Set the agents' global LLM and the LLM ${agents} to use this queue.`,
    missingSpecific: (agents: string) => `Set the LLM ${agents} to use this queue.`,
    oneAgent: (name: string) => `of agent ${name}`,
    manyAgents: (names: string[]) => `of agents ${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`,
  },

  queueEditor: {
    nameAria: 'Queue name',
    namePlaceholder: 'Queue name',
    newNamePlaceholder: 'New queue name',
    lockedName: (name: string) => `${name} queue`,
    rename: 'Rename queue',
    lockedNotice: "The default queue's team and order are fixed. To change them, duplicate the queue.",
    /** Editor tabs. */
    tabs: { team: 'Team', stops: 'Stops', recovery: 'When something goes wrong' },
    stopsHint: 'When the queue waits for you.',
    noStops: 'This queue has no stops: it has no Planner, no agents with a result to approve and no Publisher.',
    duplicate: 'Duplicate queue',
    copyName: (name: string) => `${name} (copy)`,
    hint: 'Drag to reorder. The Publisher only acts when publishing, and the agents after it, only once the MR is confirmed.',
    addAgent: 'Add agent',
    allAgentsInQueue: 'All agents are already in the queue',
    createAgent: 'Create agent',
    deleteQueue: 'Delete queue',
    createQueue: 'Create queue',
    editAria: (name: string) => `Edit queue ${name}`,
    createAria: 'Create orchestration queue',
    describeBanner: 'Rather describe it? The AI builds the queue and the agents in the free chat.',
    describeOpen: 'Open free chat',
    describePrompt: 'Create an orchestration queue for ',
    moveAria: (name: string) => `Move ${name}. Drag or use the arrow keys.`,
    removeFromQueue: 'Remove from queue',
    removeFromQueueAria: (name: string) => `Remove ${name} from the queue`,
    previewBanner: "Assistant's preview: nothing was created yet. Adjust anything and approve.",
    previewAria: (name: string) => `Preview of queue ${name}`,
    approveCreation: 'Approve creation',
    previewGone: 'The Assistant is no longer waiting for this approval: the queue was not created.',
  },

  agentEditor: {
    name: 'Name',
    namePlaceholder: 'Documenter',
    description: 'Description',
    descriptionPlaceholder: 'Documents what was implemented',
    phase: 'Phase',
    phaseDescription: 'Only checks the position in the queue; what the agent does comes from its instructions.',
    phases: {
      free: { label: 'Free', description: 'Anywhere in the queue' },
      preparation: { label: 'Preparation', description: 'Before development, like the Planner' },
      development: { label: 'Development', description: 'Everything that involves implementation' },
      validation: { label: 'Validation', description: 'Everything that checks what was implemented' },
      postDelivery: { label: 'Post-delivery', description: 'After the Publisher, once the MR is confirmed' },
    },
    instructions: 'Instructions',
    instructionsDescription: 'What the agent does and how it should act. Becomes the system instruction sent to the model.',
    instructionsPlaceholder: 'You are a technical writer: document what was implemented, with usage examples and impacts.',
    icon: 'Icon',
    color: 'Background color',
    deleteAgent: 'Delete agent',
    createAgent: 'Create agent',
    editTitle: (name: string) => `Edit ${name}`,
    builtInBadge: 'Default agent',
    singleJudge: "With a single judge there is no debate: the review becomes one model's opinion.",
    singleJudgeAddOne: 'Add one more judge to have a debate.',
    singleJudgeChooseMore: 'Choose two or more.',
    testerVisualBefore: 'With a ',
    testerVisualAfter:
      ' model, the Tester gets visual testing: it opens Chrome, navigates through what was implemented and attaches screenshots as evidence for the Reviewer judges.',
    extraInstructions: 'Additional instructions',
    extraInstructionsDescription: "Added to the agent's default instructions, which still apply.",
    extraInstructionsPlaceholder: 'E.g.: write plans as short bullet points and always cite the affected files.',
    maxCharacters: (max: number) => `At most ${max} characters.`,
    showRoleInstructions: 'Show the default instructions',
    hideRoleInstructions: 'Hide the default instructions',
  },

  agentAppearance: {
    glyphs: {
      message: 'Conversation',
      check: 'Planning',
      code: 'Code',
      search: 'Review',
      'chart-bar': 'Analysis',
      'test-pipe': 'Tests',
      bug: 'Bugs',
      terminal: 'Terminal',
      'git-merge': 'Git and MRs',
      database: 'Database',
      'shield-check': 'Security',
      lock: 'Access',
      'list-check': 'Tasks',
      calendar: 'Calendar',
      'file-text': 'Documentation',
      book: 'Knowledge',
      pencil: 'Writing',
      language: 'Translation',
      brush: 'Design',
      bulb: 'Ideas',
      users: 'Team',
      cloud: 'Infra and cloud',
      rocket: 'Deploy',
      bolt: 'Automation',
    },
    colors: {
      blue: 'Blue',
      darkBlue: 'Dark blue',
      teal: 'Teal',
      green: 'Green',
      amber: 'Amber',
      orange: 'Orange',
      terracotta: 'Terracotta',
      red: 'Red',
      magenta: 'Magenta',
      purple: 'Purple',
      graphite: 'Graphite',
      gray: 'Gray',
    },
  },
};
