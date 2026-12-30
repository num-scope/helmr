## Actions
project-folder-required = Select a project folder first
absolute-path-copied = Absolute path copied
remote-copy-only = You can only copy paths for remote folders
missing-file-or-folder = The file or folder no longer exists
launch-failed = Couldn’t open the item. Check that the app is installed.
new-chat = New chat
search = Search
toggle-sidebar = Toggle sidebar
switch-sidebar-view = Switch sidebar view
copy-absolute-path = Copy absolute path
show-in-finder = Show in Finder
show-in-folder = Show in folder
open-in-external-editor = Open in external editor
git-worktrees = Git worktrees
open-bots-sidebar = Open Bots sidebar

## Bot editor
use-current-project = Use current project
paused = Paused
on-demand = On demand
starting-soon = Starting soon
bot-next-minutes = in { $min ->
    [one] { $min } minute
   *[other] { $min } minutes
    }
bot-next-hours = in { $hours ->
    [one] { $hours } hour
   *[other] { $hours } hours
    }
bot-interval-next = { $interval } · Runs { $next }
hourly = Hourly
daily = Daily
weekly = Weekly
on = On
off = Off
host-disconnected = Host disconnected
enter-a-name = Enter a name
names-can-contain-up-to-24 = Names can contain up to 24 characters and no control characters
a-bot-on-this-host-already = A bot on this host already uses that name
group-name-is-too-long = Group name is too long
schedule-needs-project = Select a fixed project for scheduled tasks
schedule-needs-task = Describe the scheduled task
choose-avatar = Choose avatar
helmr-crew = Helmr Crew
avatar-pilot = Pilot
avatar-fox = Fox
avatar-frog = Frog
avatar-bunny = Moon Bunny
avatar-bee = Bee
avatar-cat = Peach Cat
avatar-diver = Diver
avatar-racer = Racer
avatar-sprout = Sprout
avatar-bear = Bear
avatar-owl = Night Owl
avatar-nova = Nova
use-agent-icon = Use agent icon
bot-name = Bot name
group-optional = Group (optional)
bot-group = Bot group
select-an-existing-group = Select an existing group
no-group = No group
bot-details = General
memory = Memory
schedule = Schedule
this-computer = This computer
bot-no-memory = This agent doesn’t support memory
bot-memory-placeholder = Context, preferences and conventions to remember across chats
bot-memory-warning = New chats store memory as plain text and send it to the model. Keep secrets out of it.
agent = Agent
host-no-agents = No agents available on this host
check-for-agents-again = Check for agents again
select-an-agent-first = Select an agent first
use-agent-settings = Use agent settings
model = Model
instructions = Instructions
bot-role-placeholder = Describe this bot’s role and requirements (optional)
bot-select-project = Select a fixed project or worktree
bot-project = Project
frequency = Frequency
bot-task = Task
runs-only-when-you-start-a = Runs only when you start a chat or task
task-to-run-each-time = Task to run each time
bot-schedule-paused = Resume this bot to run scheduled tasks.
bot-schedule-hint = The schedule starts when you save and runs even after you close the window.
search-providers-or-models = Search providers or models
search-models = Search models
refresh-models = Refresh models
search-projects = Search projects
bot-project-search = Search spaces, projects, branches or enter an absolute path
pin-to-project = Pin to { $project }
use-folder-term = Use folder { $term }
no-matching-projects = No matching projects

## Bot overview
open-main-chat = Open main chat
new-task = New task
view-tasks = View tasks
edit-bot = Edit bot
resume-bot = Resume bot
pause-bot = Pause bot
delete-bot = Delete bot
main-chat = Main chat
search-bots = Search bots
bot-search-placeholder = Search bots, groups or projects
templates = Templates
new-bot = New bot
no-bots-yet = No bots yet
bot-list-unavailable = No bots available right now
no-matching-bots = No matching bots
task-failed = Task failed
bot-actions = Bot actions
no-separate-tasks-yet = No separate tasks yet
needs-attention = Needs attention
in-progress = In progress
failed = Failed
completed = Completed
idle = Idle
resume = Resume

## Bot navigation
host-bots-disabled = Bots are disabled on this host
bots-are-hidden = Bots are hidden
browse-templates = Browse templates
enable-bots = Enable bots
show-bots = Show bots
all-bots = All bots
scheduled = Scheduled
filter-bots-filter = Filter bots · { $filter }
bots = Bots
delegate-to-bot = Delegate to bot
clear-bot = Switch to regular chat
delegate-code = Delegate code block to bot
delegate-changes = Delegate this turn’s changes to a bot
dispatch = Delegate
dispatch-placeholder = Describe the task…
dispatch-scope = Start a separate task with just this draft, quote and attachments. Results appear in this chat.
quote-selection = Quote
remove-quote = Remove quote
expand-quote = Expand quote
collapse-quote = Collapse quote
cancel-dispatch = Cancel delegation and keep draft
dispatch-project = Confirm task folder
dispatch-project-description = { $name } will work in the folder below. This chat will stay in its current folder.
dispatch-unconfirmed = Delivery unconfirmed. Check the bot’s tasks before retrying.
bot-retry-new-task = Retry in new task
bot-retry-target-changed = The bot’s agent or project has changed. Review both before dispatching again.
source-chat = Back to source chat
open-task = Open task
cite-result = Quote result
bot-waiting-count = { $count } waiting
bot-working-count = { $count } running
no-bots-match-this-filter = No bots match this filter
view-all = View all
bot-task-count = { $action } { $task_count ->
    [one] { $task_count } task
   *[other] { $task_count } tasks
    }
collapse = Collapse
expand = Expand
scheduled-task-failed = Scheduled task failed
bot-view-all-tasks = View all { $task_count ->
    [one] { $task_count } task
   *[other] { $task_count } tasks
    }

## Bot templates
search-bot-templates = Search bot templates
search-template-purpose = Search by name or task
start-from-scratch = Start from scratch
no-matching-templates = No matching templates
import-old-presets = Import old presets
all-templates = All templates
use-template = Use template
template-group-development = Development and debugging
template-group-testing = Testing and UX
template-group-delivery = Releases and maintenance
template-weekly = Weekly option
template-weekly-hint = Optional weekly run, off by default
template-scope = Scope
template-method = Approach
template-output = Deliverables
template-limits = Limits
template-example = Try asking

template-review = Code review
template-review-summary = Find new defects and explain what triggers them.
template-review-keywords = API review compatibility change diff pull request
template-review-scope = Start with the requested changes, files or excerpt. If no scope is given, review staged and unstaged changes. If there is no diff, ask which revisions to compare.
template-review-method = Trace the affected callers. Check API compatibility, error handling and edge cases. Report only issues introduced by the changes and explain how to trigger them.
template-review-output = Rank findings by impact. For each, give a file and line, trigger, consequence and minimal check. If you find no clear defect, state what you reviewed and what remains unverified.
template-review-limits = Give review feedback only. Do not edit files, commit code or approve a merge.
template-review-example = Check whether cancelling delegation can discard a draft.

template-debug = Debugging
template-debug-summary = Trace errors to the first failure and reproduce it.
template-debug-keywords = Build diagnostics CI compile crash logs bug troubleshooting
template-debug-scope = Start from the error, logs or reproduction steps. Establish the expected and observed behavior. If key evidence is missing, ask the single question most likely to narrow the cause.
template-debug-method = Identify the first meaningful error and separate it from cascading failures. Trace inputs and state changes, then design the smallest experiment that could disprove the leading explanation.
template-debug-output = Give the shortest reproduction, first failure location and evidence. Separate confirmed causes from hypotheses. Include the next command to run and what to expect.
template-debug-limits = Wait for a request before fixing the issue. Do not clear caches, reset environments or change settings to mask the failure.
template-debug-example = Which of these build errors caused the others?

template-perf = Performance analysis
template-perf-summary = Find bottlenecks and design a repeatable benchmark.
template-perf-keywords = profiling benchmarks slow memory latency CPU lag
template-perf-scope = Identify the slow step, workload size and metric that matters. Use existing traces and repeatable local benchmarks first.
template-perf-method = Trace the critical path. Separate computation, waiting, repeated work and allocation. Vary one factor at a time and compare runs with identical inputs and environments.
template-perf-output = Report metrics, test conditions, samples and observations. Rank likely bottlenecks by evidence and explain tradeoffs and how to retest. Without measurements, give hypotheses and a sampling plan.
template-perf-limits = Ask before changing code or load testing production. Do not claim a measured speedup from an estimate or a single run.
template-perf-example = Is the lag when scrolling long chats caused by layout or repeated rendering?

template-regression = Regression testing
template-regression-summary = Verify key behavior and flag untested risks.
template-regression-keywords = test design regression check QA unit tests coverage
template-regression-scope = Use the changes and acceptance criteria to identify visible behavior and existing guarantees. Look for relevant tests in the repository first.
template-regression-method = Choose the smallest set of tests that distinguishes old and new behavior. Include the main path, important boundaries and recovery. Run permitted local checks or provide manual steps.
template-regression-output = For each check, give prerequisites, steps, expected and actual results. Mark it passed, failed or not run. Include evidence for failures and remaining risks.
template-regression-limits = Do not change production code or weaken assertions. Ask before using external services, writing real data or running expensive tests.
template-regression-example = Verify that late search results stay hidden after I clear the search field.

template-ux = UI review
template-ux-summary = Check small windows, themes and keyboard navigation.
template-ux-keywords = interface review accessibility a11y UX focus shortcuts
template-ux-scope = Identify the screen and the user action. Note whether you can interact with the UI, inspect screenshots or only read the source.
template-ux-method = Check normal, empty, loading and error states. Look at narrow windows, long labels and both themes. Test keyboard navigation, focus restoration and accessible names when you can interact with the UI.
template-ux-output = Rank issues by how much they impede the task. Give the location, environment, steps, expected and observed behavior, a small fix and how to verify it.
template-ux-limits = Give feedback only. Mark keyboard, screen reader and interaction behavior as unverified if you have only seen screenshots.
template-ux-example = Do both buttons still fit in a narrow window with English labels?

template-docs = Docs audit
template-docs-summary = Flag stale docs, examples and broken links.
template-docs-keywords = docs review getting started documentation README local links
template-docs-scope = Start with the requested pages, version or changes. Prioritize user-facing behavior. If no scope is given, review docs affected by changes in the last seven days.
template-docs-method = Compare defaults, command arguments, UI labels and relative links against the project. Separate confirmed mismatches from unverified points and stylistic preferences.
template-docs-output = Group findings by page. Give the location, evidence and replacement wording. For broken links include the old and suggested targets. State the scope even if there are no findings.
template-docs-limits = Report only by default. Do not edit files, visit external links or run examples that change the environment.
template-docs-example = Check the English and Chinese docs against the new ways to select bots.
template-docs-task = Review local code changes from the last seven days. List affected docs, outdated passages and suggested edits.

template-release = Release checks
template-release-summary = Verify versions, migrations and rollback plans.
template-release-keywords = release checklist readiness dependencies dependency updates release notes changelog deployment
template-release-scope = Confirm the release and comparison baseline. Use the repository’s release process and acceptance checklist. If the version is unclear, ask which range to check.
template-release-method = Check versions, dependencies and lockfiles, build and test evidence, breaking changes, migrations and rollback paths. Use local records or pipeline results the user provides.
template-release-output = State whether the release is ready, blocked or missing evidence. List blockers and how to resolve them, then outstanding and passed checks with evidence. Include user-facing release notes if requested.
template-release-limits = Do not approve releases, change versions, create tags, push or deploy.
template-release-example = Compare with the last release tag and identify anything blocking this release.

template-brief = Project brief
template-brief-summary = Report progress and blockers with sources.
template-brief-keywords = weekly report daily plan handoff notes standup status digest
template-brief-scope = State the project, time period and available sources. Default to the last seven days of local commits and task records supplied by the user.
template-brief-method = Group related commits by user-visible outcomes. Separate completed, ongoing and unconfirmed work. Be explicit when external tasks are unavailable.
template-brief-output = Open with a short summary. List important changes, blockers and open decisions. Suggest up to three next steps. Link each item to a commit, file or task.
template-brief-limits = Do not invent owners, progress or deadlines. Draft the report without sending messages or updating external tasks.
template-brief-example = Summarize this week’s bot changes and list the decisions still needed.
template-brief-task = Draft a weekly report from the last seven days of local commits and available task records. Include the reporting period and any gaps.

## Bots
agent-unavailable = Agent unavailable. Check its installation or choose another agent.
bot-role-unsupported = This agent doesn’t support instructions or memory. Clear both fields or change agents.
bot-model-needs-core = Update Helmr Core on this host to select a model
agent-model-unsupported = This agent doesn’t support model selection
bot-context-limit = Instructions and memory are invalid or exceed 16 KiB in total
bot-absolute-path-hint = Enter an absolute path or leave blank to use the current worktree
chat-creation-busy = Creating a chat. Try again shortly.
host-bots-unavailable = Bots are unavailable on this host
bot-settings-updated = Bot configuration changed. Select it again.
bot-paused = Bot paused
bot-needs-project = Select a project or assign one to the bot
bot-folder-unavailable = Project folder unavailable. Edit the bot to select another.
saved-bot-missing = Saved bot missing. Reopen the Bots sidebar.
confirm-enable-bots = Enable bots on this host?
enable-bots-warning = Active schedules restart now and may incur model charges.
cancel = Cancel
enable = Enable
choose-bot = Choose bot
bot-templates = Bot templates
chats-and-tasks = Chats and tasks
bot-resume-bot = Resume bot?
bot-pause-bot = Pause bot?
bot-delete-bot = Delete bot?
switch-working-folder = Switch working folder?
discard-unsaved-changes = Discard unsaved changes?
saving = Saving
bot-deleted = Bot deleted
bot-cost-warning = Runs automatically ({ $interval }). Charges may apply.
create-and-use = Create and use
create-and-open = Create and open
save-changes = Save changes
project-folder-unavailable = Project folder unavailable. Select another folder.
delete-bot-description = Delete “{ $name }”, its memory and scheduled tasks? Existing chats will remain.
resume-bot-schedule = The schedule for “{ $name }” restarts now. Runs may incur model charges.
resume-bot-description = Allow “{ $name }” to accept new tasks.
pause-bot-description = “{ $name }” will stop accepting tasks. Active tasks will continue.
pause = Pause
you-ll-lose-your-edits = You’ll lose your edits.
discard-changes = Discard changes
bot-switch-description = “{ $name }” uses the folder below. Your draft will stay in the original project.
switch-and-use = Switch and use
keep-editing = Keep editing
back = Back

## Chat commands
fast-mode-unsupported = This model doesn’t support fast mode
speed-requires-idle-chat = Change speed in an idle chat that allows model changes
switched-to-standard-speed = Switched to standard speed
fast-mode-enabled = Fast mode enabled
use-resume-on-its-own = Use /resume on its own
chat-history-unavailable = No history available. Check the agent and Core versions on this host.
read-suggestions-failed = Couldn’t read suggestions
load-suggestions-failed = Couldn’t load suggestions
select-a-project-first = Select a project first
completions-need-core = Update Helmr Core on this host to enable suggestions
select-a-model-first = Select a model first
resume-description = Browse and resume this agent’s chats
use-standard-speed = Use standard speed
enable-fast-mode = Enable fast mode
finding-project-files = Finding project files…
loading-commands-and-skills = Loading commands and skills…
command = Command
skill = Skill

## Model and permission controls
fast = Fast
standard = Standard
use-configuration = Use configuration
supervised = Supervised
accept-edits = Accept edits
auto = Auto
full-access = Full access
on-request = On request
always-approve = Always approve
auto-approve = Auto-approve
read-only = Read only
pi-read-only-hint = Read and search files only
pi-on-request-hint = Ask before edits or commands
pi-full-access-hint = Edit and run commands freely
pi-native-hint = Pi chooses which tools to load
supervised-hint = Read only by default. Ask before writing.
accept-edits-hint = Allow workspace edits. Ask for other permissions.
auto-review-hint = Allow workspace edits. Codex reviews other permissions.
full-access-hint = Unrestricted files, network and commands
on-request-hint = Ask when a tool requests permission
grok-auto-hint = Grok assesses risk and asks when needed
always-approve-hint = Approve all tool calls without asking
use-configuration-hint = Use agent settings, which may grant full access
host-permissions-hint = Use agent permissions on the execution host
attach-files = Attach files
mock-model = Mock model
choose-model = Choose model
current-model = Choose model, currently { $name }
model-changed = Model changed from { $from } to { $to }
selection-default = Default
search-agents-or-models = Search agents or models
reload-models = Reload models
model-unavailable = Model unavailable. Select a different model.
fast-suffix = { " " }· Fast
reasoning-effort = Reasoning effort
reasoning-effort-changed = Reasoning effort changed from { $from } to { $to }
effort-and-tier = Reasoning effort and service tier
service-tier = Service tier
permissions-need-core = Update Core on this host to change permissions in this chat
permissions = Permissions
allow-mode = Allow { $mode }?
pi-native-confirmation = Pi may reuse previous tools and load extensions or MCP servers. It may edit files or run commands without asking.
grok-auto-confirmation = Grok assesses tool use and asks for confirmation when needed.
always-approve-confirmation = All tool calls will be approved automatically.
full-access-confirmation = The agent can access files outside the workspace and the network, and run commands without approval.
remember-permission-hint = This permission will apply to new chats with this agent across all projects and hosts, including newly imported terminal chats.
allow = Allow
pi-permissions-need-core = Update Core on this host to change Pi permissions
favorites = Favorites
no-favorites-yet = No favorites yet
no-matching-models = No matching models
no-local-models-found = No local models found
loading-models = Loading models
remove-from-favorites = Remove from favorites
add-model-to-favorites = Add model to favorites

## History
load-history-failed = Couldn’t load chat history
resume-chat-failed = Couldn’t resume this chat. Reload the history and try again.
local = Local
agent-chat-history = { $agent } chat history
current-folder = Current folder
same-repository = Same repository
all-folders = All folders
filter-chat-history = Filter chat history
retry = Retry
preview = Preview
opening = Opening…
resume-chat = Resume chat  ↵
no-matching-chats = No matching chats
history-empty = This agent has no saved chats yet
folder-history-empty = No chats in this folder. Try All folders.
loading-chat-history = Loading chat history…
load-older-chats = Load older chats

## File changes
file-changes = File changes
turn-changes = Changes · { $total ->
    [one] { $total } file
   *[other] { $total } files
    }
total = Total
copy-turn-changes = Copy changes from this turn
changes-copied = Changes copied
rename = Rename
add = Add
delete = Delete
write = Write
name-no-patch = { $name } · No patch
file-change-label = { $title } changes · { $file }
edit-number = Edit { $number }
collapse-file-list = Collapse file list
expand-remaining-files = Show { $count ->
    [one] { $count } more file
   *[other] { $count } more files
    }
changes-truncated = Some changes are truncated. Totals include visible changes only.

## Activity
showing-recent-summaries = Showing recent summaries
under-1s = Under 1s
elapsed-seconds = { $seconds }s
elapsed-minutes-seconds = { $minutes }m { $seconds }s
elapsed-hours-minutes-seconds = { $hours }h { $minutes }m { $seconds }s
steps-with-failures = { $count ->
    [one] { $count } step
   *[other] { $count } steps
    } · { $failures } failed
steps = { $count ->
    [one] { $count } step
   *[other] { $count } steps
    }
working-elapsed = Working · { $elapsed }
elapsed-steps = { $elapsed } · { $count ->
    [one] { $count } step
   *[other] { $count } steps
    }
working-steps = Working · { $count ->
    [one] { $count } step
   *[other] { $count } steps
    }
completed-steps = Completed { $count ->
    [one] { $count } step
   *[other] { $count } steps
    }
file-activity-count = Files and searches · { $count ->
    [one] { $count } item
   *[other] { $count } items
    }
answered = Answered
request-expired = Request expired
plan = Plan
output = Output
run-command = Run { $command }
reasoning-summary = Reasoning summary
thinking = Thinking
thought = Thought
reasoning = Reasoning
read = Read
edit = Edit
list-directory = List directory
bot-run-command = Run command
plan-progress = Plan · { $done }/{ $total }
failed-prefix = Failed ·{ " " }
step-seconds = { " " }· { $seconds }s
step-under-second = { " " }· Under 1s
step-exit-code = { " " }· Exit code { $code }
current-step = Current step
image-limit = Some images exceed the preview limit

## Timeline
stopped = Stopped
replying = Replying…
no-reply-yet = No reply yet
reply-failed = Reply failed
attachment-count = { " " }and more ({ $count } attachments)
attachment = Attachment
jump-to-question-number = Jump to question { $number }
current-reading-position = Current reading position
view-question-and-reply = View question and reply

## Chat
reconnect = Reconnect
dismiss = Dismiss
what-would-you-like-to-do = What would you like to do today?
working = Working…
chat-closed = Chat closed
chat-disconnected = Chat disconnected
chat-open-elsewhere = Open in another app
chat-retry-after-close = Close the chat there before continuing here.
fork-chat = Fork chat
bot-resume-chat = Resume chat
queued-position = Queued { $index }/{ $total }
withdraw = Withdraw
queue-full-placeholder = Queue full. Draft a message here…
queue-message-placeholder = Write your next message…
steer-placeholder = Add instructions for the current task…
connecting-placeholder = Connecting to the agent. Draft your message…
working-placeholder = Write your next message. Send when the current task finishes…
new-chat-placeholder = Describe a task, @ for files, / for commands or skills
reply-placeholder = Continue the chat, @ for files, / for commands or skills
new-chat-mentions-placeholder = Describe a task, @ for bots or files, / for commands or skills
reply-mentions-placeholder = Continue the chat, @ for bots or files, / for commands or skills
set-up-an-agent-first = Set up an agent first
run = Run
queue = Queue
steer = Steer
follow-up-behavior = Follow-up behavior
queue-description = Send messages in order after the task finishes. You can also steer with a queued message.
steer-description = Guide the current task. Messages queue if the agent can’t accept guidance.
steer-queued = Steer with queued message { $index }
queued-steer-rejected = The agent declined the message. It kept its place in the queue.
queue-action = Queue for the next turn
steer-action = Steer the current task
steer-fallback = Steering unavailable. This message will be queued.
steer-unconfirmed = Steering unconfirmed
stop = Stop
stop-cancels-queue = Stop and cancel { $queued ->
    [one] { $queued } queued message
   *[other] { $queued } queued messages
    }
waiting-for-core = Waiting for Core
enter-hint = Enter to send · Shift + Enter for a new line
command-enter-hint = ⌘ Enter to send · Shift + Enter for a new line
ctrl-enter-hint = Ctrl + Enter to send · Shift + Enter for a new line
send-message = Send message
sending = Sending
syncing-chat = Syncing chat
bot-syncing-chat = Syncing chat…
reconnect-to-read = Reconnect to view the rest of the chat
loading-older-messages = Loading earlier messages
jump-to-latest-message = Jump to latest message
markdown-copied = Markdown copied
copy-markdown = Copy Markdown
unsent = Unsent
copy-unsent-message = Copy unsent message
unsent-message-copied = Unsent message copied
waiting-for-your-answer = Waiting for your answer
allow-this-tool-call = Allow this tool call?
allow-file-edits = Allow file edits?
allow-this-command = Allow this command?
next-request = Next { $current }/{ $total }
stop-task = Stop task
folder = Folder
reason = Reason
allowed-folder = Allowed folder
no-details-provided = No details provided
deny = Deny
allow-once = Allow once
enter-an-answer = Enter an answer
agent-question = The agent has a question
type-an-answer = Type an answer
submit-answer = Submit answer
custom-answer = Or type another answer
answer-hidden = Answer hidden
draft-answer = Add reply to draft
optional-question = Answer while the task runs

## Editor
external-editor = External editor
open-in-editor = Open in { $editor }
path-resolution-failed = Couldn’t resolve the file path
file-or-directory-missing = File or directory missing
unsupported-file-type = Only files and folders can be opened
choose-editor-hint = Choose an editor in Settings → General
editor-open-failed = Couldn’t open { $editor }. Check your editor settings.

## Hosts
disconnected = Disconnected
connecting = Connecting
install-required = Install required
installing = Installing
connected = Connected
connection-failed = Connection failed
switch-host-host = Switch host, { $host }
current-host-status = Current host, { $status }
add-host = Add host
manage-hosts = Manage hosts
current-host = Current host
connect = Connect
review-installation = Review installation
switch = Switch
remove-host = Remove host
from-ssh-config = From ~/.ssh/config
ssh-alias-count = { $count ->
    [one] { $count } alias
   *[other] { $count } aliases
    }
added = Added
bot-add = Add
add-h = Add { $h }
ssh-host = SSH host
ssh-alias-or-user-host = SSH alias or user@host
enter-an-ssh-alias-or-user = Enter an SSH alias or user@host. Set the port in your SSH config.
ssh-config-unreadable = Couldn’t read ~/.ssh/config. Enter a host manually.
remote-core-hint = Helmr checks the remote service on connection and offers to install it if needed
remove-host-confirm = Remove host “{ $host }”?
remove-host-description = Helmr will disconnect and remove this host from the list. Your SSH config and remote tasks will stay intact.
remove = Remove
installing-and-connecting = Installing and connecting
back-to-this-computer = Back to this computer
install-compatible-core = Install a compatible version of helmr-core?
install-remote-core = Install helmr-core on the remote host?
install-core-description = Copy the bundled Core to the remote home directory and start it
check-again = Check again
install-and-connect = Install and connect

## Window
iris = Iris
ocean = Ocean
pine = Pine
amber = Amber
berry = Berry
graphite = Graphite
choose-agent = Choose agent
untitled-chat = New chat
remote-connecting = Connecting to the remote host
remote-connect-failed = Couldn’t connect to the remote host
add-a-project = Add a project
remote-path-prompt = Enter an absolute remote path
select-project-folder = Select project folder
discard-unsent-draft = Discard unsent draft?
keep = Keep
discard-draft = Discard draft

## Markdown
arguments = Arguments
error-output = Error output
expand-code-block = Expand code block
collapse-code-block = Collapse code block
code-lines = { $name } · { $count ->
    [one] { $count } line
   *[other] { $count } lines
    }
line-numbers = Line numbers
show-line-numbers = Show line numbers
wrap-lines = Wrap lines
enlarge-preview = Enlarge preview
source = Source
browser-preview = Preview in browser
open-in-default-browser = Open in default browser
copy-code = Copy code
code-copied = Code copied
rendering-diagram = Rendering diagram
preview-unavailable = Preview unavailable. Showing source.
partial-changes = Partial changes
copy-patch = Copy patch
patch-copied = Patch copied
image = Image
note = Note
tip = Tip
important = Important
warning = Warning
caution = Caution
rendering-formula = Rendering formula
copy-table = Copy table
table-copied = Table copied

## Media
zoom-out = Zoom out
fit-to-window = Fit to window
zoom-in = Zoom in
close-preview = Close preview
pasted-image = Pasted-image-{ $id }.png
collapse-image = Collapse image
preview-tool-image = Preview tool image
image-from-tool = Image from tool
tool-image-decode-failed = Couldn’t decode tool image
loading-image = Loading image
image-preview-failed = Can’t preview this image
reading-image = Reading image
add-up-to-8-attachments-at = Add up to 8 attachments at a time
pasted-image-failed = Couldn’t save pasted image
drop-to-attach = Drop to attach
local-files-require-agent = Choose an agent that supports local files
choose-a-valid-local-file = Choose a valid local file
remove-attachment = Remove attachment
attachments-need-support = Remove attachments or choose an agent that supports them
open-link-failed = Couldn’t open link
unsupported-link = Unsupported link
remote-path-copied = Remote path copied
copy-remote-location = Copy remote location
open-at-line = { $label } · Line { $line }
line-number = Line { $line }
reveal-failed = Couldn’t show in folder
file-not-found = File not found
copy-path = Copy path
path-copied = Path copied
reveal-in-folder = Show in folder
html-preview-failed = Couldn’t open HTML in the default browser
load-remote-image = Load remote image
preview-image = Preview image
copy-link = Copy link
copied = Copied
open-link = Open link

## Models
agent-config-unreadable = Couldn’t read agent configuration
bot-folder-changed = Working folder changed. Select the bot again.
bot-reselect = Bot changed or deleted. Select another bot.
agent-config-unsupported = This host can’t read agent configuration
agent-config-loading = Reading agent configuration
check-agent-config = Check the agent’s model configuration
bot-reselect-model = Select a model again in bot settings
reselect-model = Select a model from the current configuration

## Notifications
dbus-unavailable = Couldn’t connect to the desktop D-Bus session
notification-send-failed = Couldn’t send notification. Check the desktop notification service.
notification-needs-app = Launch Helmr.app to use notifications
notification-request-failed = Couldn’t request notification permission
notification-permission-hint = Allow Helmr notifications in System Settings
notification-request-timeout = Timed out waiting for notification permission
notification-denied = Couldn’t send notification. Check Helmr’s notification permissions.
notification-register-failed = Couldn’t register Helmr notifications
windows-notification-init = Couldn’t initialize Windows notifications
windows-notification-disabled = Notifications disabled. Check Windows notification settings.
windows-notification-failed = Couldn’t send Windows notification
notification-preview = Notification preview
notification-example = This computer · Example project · Task completed
notification-busy = Notification service busy. Try again later.

## Quick search
pinned-status = Pinned · { $status }
chat-search-terms = session agent chat { $folder } { $provider }
project-count = { $count ->
    [one] { $count } project
   *[other] { $count } projects
    }
spaces = Spaces
project = Project
worktree = Worktree
current-workspace = Current workspace
actions-bots = actions bots
action = Action
search-placeholder = Search spaces, projects, chats, bots or actions
search-empty = No matches. Try a space, project or action name.
select-open-esc-close = ↑ ↓ Select     ↵ Open     Esc Close

## Settings
install-cli-menu = Install helmr Command…
install-cli-title = Install the helmr command?
install-cli-detail = Create a symbolic link at { $path } to the command-line tool in this app. macOS may ask for administrator approval for a system-wide installation.
install-cli-confirm = Install
install-cli-ready = The helmr command is installed
install-cli-success = The link is available at { $path }. Open a new terminal window and run helmr --version to verify the installation.
install-cli-failed = Could not install the helmr command
install-cli-conflict = { $path } already exists and was left unchanged. Check the file or link before trying again.
install-cli-missing = The helmr executable could not be found. Install the command from a complete Helmr.app bundle.
general = General
appearance = Appearance
shortcuts = Shortcuts
notifications = Notifications
network = Network
network-search-terms = network proxy mode use system proxy no proxy custom proxy server authentication username password http https socks5
network-proxy = Network proxy
proxy-mode = Proxy mode
proxy-system = Use system proxy
proxy-direct = No proxy
proxy-server = Proxy server
proxy-auth = Authentication
proxy-username = Username
proxy-password = Password
proxy-password-saved = Leave blank to keep password
proxy-scope = Applies to remote image previews, desktop updates and manual local Core updates. Agents, Git and SSH use their own network settings.
proxy-invalid-server = Enter an HTTP, HTTPS or SOCKS5 proxy address such as http://127.0.0.1:7890. Enter credentials separately.
proxy-invalid-username = Enter a username without a colon.
proxy-password-required = Enter the proxy password.
proxy-keyring-error = Unable to access the proxy password. Check your system credential store and re-enter the password.
proxy-core-unsupported = Core updates require an HTTP or HTTPS proxy. SOCKS is unsupported.
proxy-saved = Proxy settings saved
updates = Updates
hosts = Hosts
general-search-terms = non-project chat folder language english 中文 简体中文 chat send message follow-up behavior queue steer enter editor open file line column custom winc vs code vscode cursor markdown right click
updates-search-terms = version desktop helmr core automatic updates notify only check now download release notes
appearance-search-terms = theme accent color layout and text full width full-width pages page width font size font family system font interface font menu and control font chat font size system light dark zoom project colors reduce motion animations transitions accessibility
shortcuts-search-terms = shortcuts restore defaults search new chat toggle sidebar copy absolute path worktrees open bots sidebar winc finder folder
notifications-search-terms = system notifications preview needs approval question task completed failed attention dock taskbar
hosts-search-terms = remote ssh hosts server connect this computer add manage
bots-search-terms = bots presets memory schedule
settings = Settings
search-settings = Search settings
search-results = Search results
no-matching-settings = No matching settings
interface-language = Interface language
theme-and-colors = Theme and colors
system-notifications = System notifications
update-mode = Update mode
enable-host-bots = Enable bots on this host
bot-saving = Saving…
disable-bots-hint = Active tasks continue when bots are disabled. Schedules restart when you enable bots again.
show-bots-hint = Show bots in the sidebar and chats
language = Language
system-default = System default
chat = Chat
open-with = Open with
custom = Custom
editor-path = Editor path
app-path-placeholder = Absolute path to the app or executable
executable-path-placeholder = Absolute path to the executable
browse = Browse…
line-arguments = Line arguments
open-file-only = Open file only
file-line-column = file:line:column
goto-file-line-column = --goto file:line:column
line-file = +line file
editor-hint = Used for project menus and file links in chats. Opens the file when no location is available.
app-editor-hint = Apps open projects and files directly. Select the editor CLI to navigate to specific lines.
custom-editor-hint = Used for project menus and file links in chats. Select a format if your editor supports line numbers.
light = Light
dark = Dark
accent-color = Accent color
show-project-colors = Show project colors
reduce-motion = Reduce motion
layout-and-text = Layout and text
full-width = Full-width pages
system-font = System font
interface-font = Menu and control font
reset-interface-font = Restore system font
font-unavailable = Using system font
font-load-failed = Couldn’t apply the selected font. Choose another font.
chat-font-size = Chat font size
decrease-font-size = Decrease font size
reset-font-size-size-px = Reset font size ({ $size } px)
increase-font-size = Increase font size
interface-zoom = Interface zoom
shortcut-hint = Use ⌘⇧ with a letter or number. Avoid system and editing shortcuts.
shortcut-conflict = ⌘{ $value } is assigned to “{ $action }”
navigation-and-windows = Navigation and windows
chats-and-bots = Chats and bots
press-new-keys = Press new keys…
reset-this-shortcut = Reset this shortcut
shortcut-in-use = Another action uses this shortcut
restore-defaults = Restore defaults
dock-attention = Bounce the Dock icon when in background
taskbar-attention = Flash the taskbar when in background
request-attention = Request attention when in background
approval-or-answer-needed = Approval or answer needed
task-completed = Task completed
bot-task-failed = Task failed
preview-notification = Preview notification
sending-notification = Sending notification
notification-submitted = Submitted to the system. If no banner appears, check your notification settings.
notification-submitted-macos = Submitted to macOS. Display mirroring, screen sharing, or Focus may hide the banner.

## Sidebar
show-more = Show more
unpin = Unpin
pin-agent = Pin agent
remove-empty-space = Remove empty space
rename-space = Rename space
new-space = New space
copy-worktree-name = Copy worktree name
copy-project-name = Copy project name
worktree-name-copied = Worktree name copied
project-name-copied = Project name copied
pin-project = Pin project
move-to-space = Move to space
edit-project = Edit project
remove-project = Remove project
new-chat-shortcut = New chat  ⌘{ $key }
waiting = Waiting
now = Now
minutes-ago = { $min }m
hours-ago = { $hours }h
days-ago = { $days }d
filter-count = { $noun } · { $count }
collapse-sidebar-shortcut = Collapse sidebar  ⌘{ $key }
expand-sidebar = Expand sidebar
waiting-blocked = Waiting · { $blocked }
view-chats-needing-attention = View chats needing attention
view-agents = View agents
back-to-view = Back to { $view }
search-shortcut = Search  { $hint }
current-view = Current view
switch-view = Switch view
browse-bot-templates = Browse bot templates
add-project = Add project
manage-spaces = Manage spaces
project-actions = Project actions
worktree-actions = Worktree actions
all-chats = All chats
chats = Chats
clear-status-filter = Clear status filter
sort-and-display = Sort and display
group-by-status = Group by status
group-by-space = Group by space
sort-by-recent-activity = Sort by recent activity
show-idle-agents = Show idle agents
show-last-activity-time = Show last activity time
syncing-chats = Syncing chats…
no-chats-with-this-status = No chats with this status
no-active-chats = No active chats
no-open-chats-yet = No open chats yet
no-space = No space
remote-path-placeholder = Absolute remote path, e.g. /srv/project
absolute-remote-path = Absolute remote path
project-already-added = This folder is already a project
space = Space
color = Color
slate = Slate
coral = Coral
grass = Grass
apricot = Apricot
sky = Sky
lavender = Lavender
teal = Teal
light-gray = Light gray
color-swatch = { $name } swatch
save = Save
remove-project-confirm = Remove project “{ $project }”?
remove-project-description = This removes the project from this space only. Files, running agents and chat history will remain.
space-name = Space name
name-already-in-use = Name already in use
completed-unread = Completed · Unread
closed = Closed
connection-lost = Connection lost
creating-chat = Creating chat
draft-number = New chat { $number }
close-draft = Close draft
more-tabs = More tabs
draft = Draft
new-project-chat-shortcut = New chat in this project  ⌘{ $key }

## Session state
workspace-sync-invalid = Invalid workspace data from Core. Sync paused.
workspace-sync-reloaded = Loaded spaces from Core and preserved changes from other clients
workspace-sync-unsupported = This Core version can’t sync spaces. Using local settings.
submit-failed = Can’t submit right now. Check the Core connection.
compact-needs-core = Update Helmr Core on this host to compact context
compact-idle-only = Send /compact on its own in an existing idle chat
attachments-unsupported = This agent doesn’t support attachments
message-too-long = Message exceeds 64 KiB. Send it in parts.
worktree-not-ready = Worktree unavailable. Refresh the sidebar and check the folder.
invalid-project-folder = Choose a valid project folder first
connection-lost-saving = Connection lost. Check whether your changes were saved.
agent-no-models = No models available in the agent configuration
chat-restored = Chat restored. Review your draft before sending.

## Updates
release-notes = Release notes
local-core-not-found = Local Core not found
core-update-launch-failed = Couldn’t start the Core updater
core-version-failed = Couldn’t read Core version
core-update-interrupted = Core update interrupted
core-update-available = Core { $v } is available in Settings → Updates
core-updated = Helmr Core updated to { $v }
app-updates = App updates
app-updates-disabled = App updates are unavailable in this build
automatic-app-hint = Check and download on startup and every 24 hours
notify-app-hint = Check on startup and every 24 hours. Download manually.
manual-app-hint = Check only when you click Check now
core-updates = Core updates
custom-core-hint = Manage your custom Core installation manually
core-updates-disabled = Core updates are unavailable in this build
automatic-core-hint = Check on Core startup and every 24 hours. Install compatible versions automatically.
notify-core-hint = Check on Core startup and every 24 hours. Install manually.
manual-core-hint = Check only when you click Check now
automatic = Automatic
notify-only = Notify only
update-mode-save-failed = Couldn’t save update mode. Check the data folder.
view-release-notes = View release notes for { $repo }
preparing-to-restart = Preparing to restart…
update-available = Update available
up-to-date = Up to date
last-checked = Last checked { $time }
no-checks-yet = No checks yet
check-for-updates = Check for updates
check-now = Check now
check-only-hint = Check versions, then choose what to update
verifying-download = Downloading and verifying update…
checking-for-app-updates = Checking for app updates…
pending-drafts-warning = Handle unsent messages and attachments and wait for pending changes to finish saving.
restart-tasks-warning = This update needs to stop local Core. Wait for tasks and approvals to finish.
restart-wait-for-core = Wait for Core to finish before restarting to install the app update.
update-downloaded = Downloaded
restart-and-update-to = Restart and update to
download = Download
installing-core = Updating Core. Agents will keep running…
checking-for-core-updates = Checking for Core updates…
supervisor-update-deferred = New Core active. The supervisor will update when idle.
update-to-v = Update to { $v }
invalid-update-public-key = Invalid update public key
invalid-update-url = Invalid update URL
enable-updates-hint = Install an official build to enable updates
signature-invalid = Invalid signature or manifest. Installation blocked.
update-check-failed = Update check failed. Try again later.
download-failed = Download or verification failed. Try again.
release-unavailable = No release available for this platform
update-folder-missing = Can’t find the update folder
update-package-missing = Update package missing. Check again.
update-package-unreadable = Can’t read the update package
verification-failed = Verification failed. Installation canceled.
executable-missing = Can’t find the current executable
core-busy = Core can’t stay running for this update. Check that it responds and retry after tasks, approvals, uploads and Git operations finish.
updater-launch-failed = Couldn’t start the updater. Try again.
update-interrupted = Update interrupted
restart-update-title = Helmr { $v } is ready to install
restart-update-detail = Restart the app to install the update? Tasks continue if Core is compatible and running independently. Helmr will ask again before changing Core.
core-change-title = Installing Helmr { $v } may change Core
core-compatibility-unknown = This release has no Core compatibility information. Continuing may switch to the bundled Core. Cancel to keep your current versions.
core-protocol-change = This app release needs a different Core protocol. Continuing will also switch to a compatible Core.
core-preserve-failed = Helmr couldn’t keep a verified copy of your current Core. Cancel to retry later, or continue to allow the bundled Core.
restart-with-core = Allow Core change and restart
remind-later = Remind me later
restart-now = Restart now
update-reminder-set = We’ll remind you again in one hour.
app-available = available. Download in Settings → Updates

## Spaces
all-spaces = All spaces
no-projects-yet = No projects yet
no-projects-in-this-space = No projects in this space
default-space = Default space

## Git
loading = Loading
no-branch = No branch
remote = Remote
switch-branch = Switch branch, currently { $branch }
branch-picker-placeholder = Search or enter a branch name
loading-branches = Loading branches
branch-in-use = Wait for the agent to finish before switching branches
value-in-use = { $value }  ·  In use
create-and-switch-to-name = Create and switch to “{ $name }”
bare-repository = Bare repository
detached-head = Detached HEAD · { $commit }
new-worktree = New worktree
open-worktree = Open worktree
copy-branch-name = Copy branch name
branch-name-copied = Branch name copied
copy-commit-id = Copy commit ID
commit-id-copied = Commit ID copied
delete-worktree = Delete worktree
core-is-busy-refresh-later = Core is busy. Refresh later.
switched-to-branch = Switched to { $branch }
created-worktree-unavailable = Worktree created but folder unavailable. Refresh the list.
core-unavailable = Core unavailable. Try again later.
bot-delete-worktree = Delete worktree?
loading-worktrees = Loading worktrees
refresh-worktrees = Refresh worktrees
not-git-repository = This project isn’t in a Git repository
worktrees-empty = No Git worktrees available in this folder
new-branch = New branch
existing-branch = Existing branch
branch-placeholder = New branch name, e.g. feature/chat
new-branch-name = New branch name
branch-needs-commit = Make a commit on this branch before creating a worktree
worktree-base-hint = Based on the current commit of { $branch }. Excludes uncommitted changes and untracked files.
no-unused-branches = No available local branches. Open checked-out branches from the list.
choose-unused-branch = Choose an unused local branch
worktree-folder = Worktree folder
creating = Creating…
remove-worktree-description = The branch and commits will remain. Deletion stops if this folder contains changes or extra files.
folder-unavailable = Folder unavailable
locked = Locked
main-worktree = Main worktree
branch-name = Branch name
remove-project-first = Remove the project in this folder from the sidebar first.
agent-status-unavailable = Can’t check agent status. Try again later.
worktree-active-chats = End active chats in this worktree first.
worktree-linked-bot = Pause the bot attached to this worktree or change its working folder first.
worktree-drafts = Handle unsent drafts in this worktree first.

## Agent settings
agent-settings = Agents
agent-search-terms = cli agents codex pi grok version command executable binary path install detect
agent-settings-hint = Switches affect model selection for new chats only. Install and sign in to each agent in a terminal on this host.
agent-upgrade-hint = Update Core on this host to see versions and configure paths.
checking-agents = Checking agents
agent-install-guide = Install guide
agent-not-detected = Executable not detected
agent-detected = Detected
agent-missing-override = Custom path unavailable
agent-path = Executable path
agent-path-for = { $agent } executable path
agent-auto-detect = Auto-detect or enter an absolute path on this host
reset-agent-path = Reset
agent-invalid-path = Enter an absolute path to a valid executable on this host
agent-save-failed = Couldn’t save the path. Check the data folder on this host.
agent-detection-failed = Couldn’t check agents. Try again later.
agents-disabled-hint = Enable an agent in Settings → Agents

welcome-title = Welcome to Helmr
welcome-description = To work locally, install a coding agent and sign in from your terminal.
welcome-local = Local agents
welcome-hint = Helmr checks for the CLI only. For SSH, skip setup and use the sidebar.
welcome-offline = Can’t reach the local service to check agents. You can still select a project.
welcome-skip = Skip setup
welcome-next = Next
welcome-project = Start your first chat
welcome-trust = Choose a project folder you trust. Your agent will work in this folder.
welcome-no-folder = No project folder selected
welcome-browse = Choose folder
welcome-change = Change folder
welcome-use-example = Add a sample question to the message box
welcome-example = Where is the entry point? Walk me through the key files in startup order without changing any code.
welcome-send = After opening the project, review the model and permissions below the message box before sending.
welcome-open = Open project
project-picker-unavailable = Couldn’t open the folder picker. Try again later.

close-agent = Close agent
close-agent-named = Close agent “{ $title }”
close-agent-confirm = Close this agent?
close-agent-hint = You won’t be able to continue this chat in Helmr.
close-agent-running = The current task will stop and queued messages will be cleared.
close-agent-draft = Unsent text and attachments will be discarded.
close-agent-failed = Couldn’t close the agent. Check your connection and try again.

personal-chats = Chats
new-personal-chat = New chat
new-personal-chat-shortcut = New chat  ⌘{ $key }
start-personal-chat = Start a chat
chat-folder = Non-project chat folder
chat-folder-hint = Agents work in this folder when no project is selected.
chat-folder-default = Restore default
chat-folder-remote = Helmr in the remote host’s Documents folder
chat-pinned = Pinned
chat-today = Today
chat-yesterday = Yesterday
chat-earlier = Earlier
chat-update-core = Update Helmr Core on this host to start chats outside projects
chat-file-hint = Send the first message to reference files in the chat folder
