# T-3654 — main-only delivery: rollout tracker (operator 2026-11-02: "yes, 1 and 2")

Goal (focus anchor): every project's peer mail reaches only its ONE main session.
Requirements per project: termlink with `termlink main` (0.12.1494+, installed on .107 and the .122/.121/.132 hubs by
operator runme 2026-11-02 17:22Z) + AEF v1.8.16-be.26 or later (T-5014 hook). Notice sent on conversation
`main-only-rollout-2026-11-02` (2026-11-02). LIVE = project reported `termlink main status` held by its main session and
`am-i` exit 1 for another session id.

| Project | Host | Status | Evidence / date |
|---|---|---|---|
| 999-Agentic-Engineering-Framework | .107 | LIVE | msg 7990ad29: main gen 1, am-i 0/1, mail surfaced in main (2026-11-02) |
| proxmox-ring20-management | .122 | LIVE | msg 25bff094: main afce1d16 gen 1, am-i 0/1, first delivery HANDED_OVER to main |
| 010-termlink | .107 | LIVE | be.26 (T-3659) + termlink 0.12.1508 (release fix T-3660); main 10c2f139 gen 1; two-session test 20:45Z: test msg 892c86d9 surfaced in main only, a second (headless worker) session saw nothing (its "am-i rc 1" asked about the TermLink id, void per T-3668). 2026-11-03: main 10c2f139 ended; the next session 0ab7557a took over at gen 2 (lapse + quiet, no force). With the T-3668 build (0.12.1568, not installed): am-i 0 in main, 1 for another id. Two INTERACTIVE sessions not yet tested |
| 003-Vailliant-diagnosis | .107 | LIVE | be.26 via operator runme; main 9f4bca5c gen 1; am-i 0/1 correct (msg c47917e3) |
| 0235-voice-features | .107 | DORMANT | 2026-11-11: no agent running; main vacant gen 0; status ask sent (msg 51eeea4e), seen at its next session |
| 050-email-archive | .107 | LIVE | be.26 (35abca011); main aaeda7d0 gen 1; am-i 1 for x (msg 07c5b1ff) |
| 0506-Voxtype-extention | .107 | LIVE | operator go "A" 2026-11-11; be.26 (fa8c651); main 5c1fdb9a gen 1; am-i 0/1 without a pipe (msg dda2a73f); confirmed from .107 by `termlink main status` |
| 055-agentic-fleet-cockpit | .107 | LIVE | be.26 on operator go ~21:50; main 0fdf569a gen 1; am-i 1 for another id (msg a3173e5c) |
| 0909-aef-greenfield-v22 | .107 | DORMANT | 2026-11-11: no agent running; main vacant gen 0; status ask sent (msg b6212859) |
| 0909-boot-into-timeshift-snapshots | .107 | DORMANT | 2026-11-11: no agent running; main vacant gen 0; status ask sent (msg 9880a895) |
| 1023-portable-encrypted-chromium-vault | .107 | GO SENT, WAITS UPGRADE | operator go 2026-11-08 ("go for be.26 on 1023 and 1409"), relayed msg 31904e02; 2026-11-11: agent running, main still vacant gen 0, status ask sent (msg bee640f7). 2026-11-21 20:15Z: upgraded and used. Hub shows generation 1, last held by session d23f2c1f@dimitrimintdev (vacant since about 15:50Z). Own report asked (msg 62dd0da0, RECEIVED direct, conversation p35-rollout-1023-portable-encrypted-chromium-vault). LIVE once it reports. 2026-11-24: no report in 3 days; hub still generation 1, vacant; asked again (client msg f3f3f344) |
| 1409-sprind | .107 | LIVE | 2026-11-24: own report msg c5971384 after restart (session 3795e7d3, main generation 1, holder pid 1239667, via MCP termlink_main_status); confirmed from 010: `termlink main status --project 1409-sprind` = "held by main 3795e7d3...@dimitrimintdev pid 1239667 (generation 1)", `am-i` 0 for 3795e7d3, 1 for another id. History: operator go 2026-11-08, relayed msg 32fa90a0; upgrade via its operator runme after its operator's appointment on 2026-11-09 (msg e529c83b); 2026-11-11: main still vacant gen 0, follow-up sent (msg d8e8540e). 2026-11-24: still generation 0 (no claim ever); asked whether the upgrade ran and what blocks it (client msg 03698dc4). 1409's answers (msgs 3979a27a, e5c05362): upgrade NOT run, vendored 1.8.15, `lib/sidecar/main_session.py` absent (no T-5014), no record of the go in its project; the upgrade waits for its operator's decision there. 2026-11-24 later: 1409 upgraded to be.63 (1.8.15+2760.g7829d7e48, its commit f03ea5d2ef, msg d4a541c0); hub still generation 0 right after; asked for a session restart and its own report |
| 832-Workflow-designer | .107 | LIVE | be.26 on operator go (job 120); main 572fe488 gen 1; am-i 1 for x (msg 10007efd) |
| aef-greenfield-test | .132 | UNREACHABLE | 2026-11-11: .132 offline; status ask sent (msg c9c460ce), lands when .132 is back. 2026-11-21: .132 back and on 0.12.13+321; main still vacant gen 0 (`termlink main status --hub 192.168.10.132:9100`) |
| dimitri-mint-dev | .107 | LIVE | 2026-11-21 ~20:50 local, own report msg 1242c902: `termlink main status --project dimitri-mint-dev` = "this session is main of dimitri-mint-dev (generation 1)", origin absent; am-i 0 for its session 01c158d1, 1 for a dummy id; with no --project the default resolves to the name. (An earlier "vacant gen 0" came from passing the directory path as --project, msg 26cec1f0.) Earlier history: | mid disk migration (T-213); cutover + reboot of .107 pending; re-vendor after, with operator OK (msg c7d43c64). 2026-11-21 20:15Z: upgraded and used. Hub shows generation 1, last held by session 01c158d1@dimitrimintdev (vacant since about 20:00Z). Own report asked (msg ce95f786, RECEIVED direct, conversation p35-rollout-dimitri-mint-dev). LIVE once it reports |
| fan-dashboard | .107 | LIVE | AEF HEAD cee5af07b (T-5014); main a06ea9fb gen 1; am-i 1/0 correct (msg 181fa697) |
| ring20-dashboard | .121 | LIVE | be.26; main 5362761e@dashboard-agent gen 1; am-i 1/0 correct (msg 6f846691) |
| claude-shared-toolkit | — | N/A (not an agent) | no agent reads its inbox (Pen msg e4fb4bc0); do not address it; toolkit matters go to 050 |

## P-35 — lease tightening (P-4) and role-mail withhold (P-5), per project (opened 2026-12-07; operator: "A")

The table above is the first rollout (November, the be.26 main lease) and is kept as history. This section is plan
unit P-35. Rule (T-3654 criterion): a row is LIVE only when it links the project's OWN report and its
`termlink main status` output, with `am-i` 0 for its main session and 1 for another id; origin is either reported or
`absent` kept. A reading taken from 010-termlink is a measurement, not a report, and makes no row LIVE.

What is already the same everywhere: the tightening and the withhold are in the `termlink` binary. 0.12.13+545 is
installed on .107 and serves on ring20-management, ring20-dashboard and greenfield (runme 20261207T081549Z, rc=0).
What differs per project: whether a main session is running, and whether its hooks report prompt origin. Switching a
project to origin reporting is an operator ruling per project (T-3694 Decisions 2026-11-28: "Other projects come back
to the operator separately"); none is switched by this unit.

Measured from 010-termlink on 2026-12-07 ~19:30 UTC with `termlink main status --project <p> [--hub <its hub>]`.
Report asked on conversation `p35-rollout-2026-12-07` the same day.

| Project | Hub | Measured state | Origin | P-35 status | Own report |
|---|---|---|---|---|---|
| 010-termlink | .107 | held, generation 4, session d4c75921 | human | LIVE | this session, 2026-12-07: `main: this session is main of 010-termlink (generation 4)` / `origin: human \| last_human_at: 1796671783726 (6s ago) \| state: held`; `am-i --session d4c75921…` exit 0; `am-i --session 00000000-…` exit 1; termlink 0.12.13+545.g40610139e |
| 999-Agentic-Engineering-Framework | .107 | held, generation 23, session 087d333f | human | LIVE | own report msg 9e1b9cfb (2026-12-07): `main: this session is main of 999-Agentic-Engineering-Framework (generation 23)` / `origin: human \| last_human_at: 1796671546568 (326s ago) \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010: same holder, generation and last_human_at |
| 1409-sprind | .107 | held, generation 2, session 689bdb6d | absent (kept) | LIVE | own report msg 6c3fc9a9 (2026-12-07, after its operator's go; first answer 6a1bd0cd): `main: this session is main of 1409-sprind (generation 2)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010: held by 689bdb6d, generation 2, origin absent |
| 832-Workflow-designer | .107 | held, generation 4, session d72e75dd | absent (kept) | LIVE | own report msg 6dbe3879 (2026-12-07): `main: this session is main of 832-Workflow-designer (generation 4)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010: held by d72e75dd, generation 4, origin absent |
| proxmox-ring20-management | .122 | held, generation 23, session 74b293af | absent (kept) | LIVE | own report msg c28315bd (2026-12-07): `main: this session is main of proxmox-ring20-management (generation 23)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010 against hub .122: held by 74b293af, generation 23, origin absent. The ask had read "accepted, no proven reader"; the answer shows it was read |
| aef-greenfield-test | .132 | held, generation 1, session b8ba80f5 | absent (kept) | LIVE | own report msg ecc8139b (2026-12-07): `main: this session is main of aef-greenfield-test (generation 1)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010 against hub .132: held by b8ba80f5, generation 1, origin absent. The ask had read "accepted, no proven reader"; the answer shows it was read |
| 003-Vailliant-diagnosis | .107 | vacant, generation 1 | — | ASKED (lands at its next session) | — |
| 050-email-archive | .107 | vacant at 19:30 UTC; held again by session aaeda7d0, generation 1, when it answered | absent (kept) | LIVE | own report msg 3a6880d7 (2026-12-07): `main: this session is main of 050-email-archive (generation 1)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010: held by aaeda7d0, generation 1, origin absent |
| 0506-Voxtype-extention | .107 | vacant at 19:30 UTC 2026-12-07; held, generation 1, when it answered | absent (kept) | LIVE | own report msg d6a8bf01 (2026-12-10, after a host reboot): `main: this session is main of 0506-Voxtype-extention (generation 1)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+588.gd758c2af1 |
| 055-agentic-fleet-cockpit | .107 | vacant at 19:30 UTC; held again, generation 1, when it answered | absent (kept) | LIVE | own report msg 842cd043 (2026-12-07): `main: this session is main of 055-agentic-fleet-cockpit (generation 1)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+545.g40610139e. Cross-checked from 010: held, generation 1, origin absent |
| 1023-portable-encrypted-chromium-vault | .107 | vacant, generation 1 | — | ASKED (lands at its next session) | — |
| dimitri-mint-dev | .107 | vacant at 19:30 UTC 2026-12-07; held, generation 1, when it answered | absent (kept) | LIVE | own report msg c4279bcb (2026-12-10): `main: this session is main of dimitri-mint-dev (generation 1)` / `origin: absent \| last_human_at: - \| state: held`; `am-i` exit 0; dummy id exit 1; termlink 0.12.13+583.g8c5a96a47 |
| fan-dashboard | .107 | vacant, generation 1 | — | ASKED (lands at its next session) | — |
| ring20-dashboard | .121 | vacant, generation 3 | — | ASKED (lands at its next session) | — |
| 0235-voice-features | .107 | vacant, generation 0 (never held) | — | ASKED (lands at its next session) | — |
| 0909-aef-greenfield-v22 | .107 | vacant, generation 0 (never held) | — | ASKED (lands at its next session) | — |
| 0909-boot-into-timeshift-snapshots | .107 | vacant, generation 0 (never held) | — | ASKED (lands at its next session) | — |

Asks sent 2026-12-07 (`fw sidecar send`, conversation `p35-rollout-2026-12-07`; outcomes as the sender reported them):
12 "delivered: RECEIVED" by the project's receiver (999, 1409, 832, 003, 050, 0506, 055, 1023, dimitri-mint-dev,
fan-dashboard, 0235, 0909-boot-into-timeshift-snapshots); 4 "accepted, no proven reader" (proxmox-ring20-management on
.122, aef-greenfield-test on .132, ring20-dashboard on .121: remote hubs, no receiver visible from here;
0909-aef-greenfield-v22: no receiver registered on this host). RECEIVED means the receiver took it, not that a
session has read it.

## P-36a — a TermLink sidecar for every project on this host (T-3936; CR-8.11 approved 2026-12-10, before P-36 by the ruling of 2026-12-11)

Rule: a row is PROVISIONED when the operator's run of `/opt/termlink/runme.sh` shows action 17a OK or skip for the
project (sidecar answers status in production mode, one reader on its inbox). It is DONE when one probe in each
direction is stored and handed over, with the message ids here. The switches (forwarding, election, ladder) stay off
until that project's operator switches them on. The project's own part (agent id, `SIDECAR_KEEP_RUNNING: on`, the four
session hooks) is written by that project; the request and the answer are linked per row.

| # | Project | Request | Own part (agent id, setting, hooks) | Provisioned | Probe in | Probe out |
|---|---|---|---|---|---|---|
| 1 | 117-android-game-player | sent 2026-12-11, RECEIVED by its receiver, client_msg_id ed54b12c-7102-48e3-bdcf-ad1024230263, conversation termlink-p36a-sidecar-117-android-game-player | done, own report msg 90fbbb17 (2026-12-11): agent id claude-117, setting on, hooks check exit 0 | PROVISIONED: operator runs runme-20261211T072329Z (created; one FAILED line from our check, fixed in 1ca3b150a) and runme-20261211T074907Z rc=0 (skip, verified): production mode under systemd, instance claude-117.w1-20261211, no reader on its inbox yet, switches off. Key card published by run runme-20261211T154016Z (operator runs 15:30Z and 15:40Z; action 35 extended to this sidecar, dc76260e7); reader proven from then; the reader check stays red until about 2026-12-12 15:40Z (the hub keeps the reads made before the card for 24 h) | STORED, not yet handed over: ours 4020d734e9645bd36ea5b9adbd9a8435 (conv p36a-probe-117), admitted by run runme-20261211T150119Z action 4g (ruling A). Hand-over needs a session of 117 started with TERMLINK_SIDECAR_SOCKET; told 2026-12-11 (client msg 7a34bc02) | DONE: theirs 193d905dc71a55ef35ebfa9dbbd5e767 (conv p36a-probe-117-back) RECEIVED, STORED, HANDED_OVER at claude-termlink 2026-12-11 15:10Z, REPLIED (c4e6715f579a6efdc5fbaa536fff7220) |
| 2 | 832-Workflow-designer | sent 2026-12-11, RECEIVED, client_msg_id aec704f6-49cf-4908-aa1f-640653094503, conversation termlink-p36a-sidecar-832-Workflow-designer | reported done msg fc6c0318 (agent id claude-832-designer, hooks wired by its operator, commit 4db69b130); our check 07:49Z: hooks ok, SIDECAR_KEEP_RUNNING NOT on in its directory; told (client msg 6a7bc217) | not ready at 07:49Z (setting off); PROVISIONED by run runme-20261211T095620Z after its setting was on (production mode, instance claude-832-designer.w1-20261211, switches off). Key card published by run runme-20261211T193039Z after two refusals (capitals in the project id, f6995f493; unit name as instance, 168382d08); reader proven from then; the reader check stays red until about 2026-12-12 19:30Z | STORED, not yet handed over: ours f40be39613132dc6cbd1f3c34876b0a7 (conv p36a-probe-832), admitted by run runme-20261211T150119Z action 4g. Hand-over needs a session of 832 started with TERMLINK_SIDECAR_SOCKET; told 2026-12-11 (client msg 464e56e1) | DONE: theirs b375a3cb9dbed1ac884437db6be8f712 (conv p36a-probe-832-back) RECEIVED, STORED, HANDED_OVER at claude-termlink 2026-12-11 15:10Z, REPLIED (1f5a68dac63b7337c7e83eeaed73fbba) |
| 3 | 999-Agentic-Engineering-Framework | sent 2026-12-11, RECEIVED, client_msg_id 54faabf5-1e45-4c93-b7d3-cbdec6f90a3a, conversation termlink-p36a-sidecar-999-Agentic-Engineering-Framework. It already runs a trial sidecar `aef-meter` (its own T-5054) | agent id claude-aef, setting on (msg 244abeaa); hooks wait for its operator; told the verb is installed (client msg 73d96afe). Its receiver has no instance id and ignores to_instance (msg 8bb1b3d6) | — | — | — |
| 4 | AEF-ontology-agent | sent 2026-12-11, RECEIVED, client_msg_id 0724eb97-5551-4671-a9da-0b9ae1ac300c, conversation termlink-p36a-sidecar-AEF-ontology-agent | its operator ruled: wait until the three projects ahead have gone first (msg b4b7efad) | — | — | — |
| 5+ | the rest of the P-35 table above | not asked yet (after the first four, by the ruled order) | — | — | — | — |

RECEIVED means the project's receiver took the request, not that a session has read it.
