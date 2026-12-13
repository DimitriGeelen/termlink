# T-3553 — Supervised lifetimes and real isolation: research artifact

Inception T-3553 (SEV-1 fix 4), created 2026-10-22 from the T-3549 remediation ruling ("A, as recommended":
T-3550 env by construction, T-3551 detector, T-3552 one tmux server per project, **T-3553 inception, later**).
Its recorded recommendation was DEFER with a one-line rationale and no evidence. This artifact (written 2026-12-13
under T-3996, audit finding C-001) measures where the question stands today, so it can be decided from the record.

## The question

The six-review synthesis (`docs/reports/T-3549-incident/synthesis-six.md`, items 5-6) named two things beyond
the env fixes:

1. **Supervised lifetimes:** tmux servers and the hub as supervised units, not children of a login session.
   The SEV-1 kill was an ordinary root-slice teardown on an ssh logout (13:38:43.889).
2. **Real isolation:** separate non-root Unix users per project. "Everything runs as root today", so per-project
   sockets only prevent accidents, not a misbehaving agent.

T-3553 bundles both, plus resource limits. They have very different costs and they are now in very different states.

## Measured 2026-12-13 on .107

| Piece | Supervised? | User | Limits | Evidence |
|---|---|---|---|---|
| Hub | yes, `termlink-hub.service`, `Restart=on-failure` | root | none (`MemoryMax=infinity`) | `systemctl show termlink-hub.service` |
| Sidecars (6) | yes, `termlink-sidecar@*.service`, `Restart=always` | root (no `User=`) | none | `systemctl show termlink-sidecar@…` |
| tmux servers | **yes**: 38 transient units `termlink-tmux-tl-<project>-<hash>.service` in `system.slice`, `KillMode=control-group`, `Restart=no` | root | none | `systemctl list-units 'termlink-tmux-*'`; T-3620 (bd83438c8) |
| Claude sessions in them | inherit their tmux unit's cgroup (e.g. `/system.slice/termlink-tmux-tl-0506-voxtype-extention-3b0c2ece.service`) | root (14 `claude`, 43 `node`) | none | `/proc/<pid>/cgroup` |
| Per-project tmux servers | on (T-3806, `/etc/termlink/tmux-per-project`) | — | — | runme action 31 |
| Non-root precedents | `dimitri-mint-dev` (uid 1000) runs its own Claude; `testdev` (uid 1001) runs the canary pair's sessions (T-3361, T-3416, T-3685) | — | — | `ps`, `getent passwd` |

Other facts:

- The audit's process-placement check passes: no long-lived agent process sits in a non-lingering session scope.
  An ssh logout can no longer tear down the agents. That was the SEV-1 mechanism; it is closed.
- No process was killed for lack of memory in the last 60 days (`journalctl -k`: the only "Out of memory" lines are
  NVIDIA GPU allocator assertions at 2026-12-10 19:05:51). So there is no measured case for resource limits yet.
- `/var/lib/termlink` is `drwx------ root`; the hub socket is `srwxr-xr-x root`. Every agent can read every project's
  files, secrets and the hub secret because every agent is root.

## Where each half stands

**Supervised lifetimes — built.** T-3620 moved every tmux server into its own transient systemd unit outside the
caller's session and cgroup (live-proven with an old-binary control). The hub and sidecars were already systemd
units. The SEV-1 mechanism (a logout killing the slice) cannot recur for these processes. What is not there:
`Restart=` for tmux units (a crashed server is not restarted; its sessions are gone either way, so a restart
would only bring back an empty server) and resource limits (no evidence they are needed).

**Real isolation — not started, and large.** Running each project's agents as their own Unix user would touch:

1. File ownership: every project tree under `/opt` (root-owned today), their `.context/` state and logs.
2. Hub access: the hub socket and `hub.secret` are root-only; each user needs a scoped token (the mechanism exists:
   T-3615 scoped tokens, T-3756/T-3781 for `dimitri-mint-dev`).
3. Sidecars: one `User=` per instance; their state dirs under `/var/lib/termlink-sidecar/` re-owned.
4. Claude credentials per user (T-3685 showed this takes an operator step per user, at the terminal).
5. tmux units with `User=`; the launcher (`tmux_spawn.rs`) picks the user from the project.
6. Cron jobs, canaries and runme actions that assume root and read across projects.
7. git credentials and push paths per user.
8. The framework (AEF) assumes one user in places (shared `/tmp` paths: AEF T-5814, P-066/P-067), so mixed-user
   hosts surface its bugs first.

The precedents (`testdev`, `dimitri-mint-dev`) show the pieces work for one user at a time; nobody has measured
the migration of a whole project.

## Options

- **A. Split.** Record the supervision half as done (T-3620, T-3806, systemd hub/sidecars), with the two small
  leftovers named (tmux `Restart=`, limits) and not built until evidence asks. Keep real isolation as its own
  question, DEFER with an explicit revisit trigger.
- **B. GO on isolation now:** a pilot that moves one low-risk project (e.g. the canary project, already testdev)
  fully to its own user, measuring each of the eight items above, before any fleet decision.
- **C. NO-GO on isolation:** accept root-for-all on a single-operator host; rely on env-by-construction (T-3550),
  per-project servers (T-3552/T-3806) and detectors (T-3551).
- **D. Keep T-3553 as is** (one DEFER for both halves).

## Recommendation for T-3553

**A (split), with isolation DEFERRED.** The half that caused the SEV-1 is built and proven; carrying it inside an
open DEFER hides that. Isolation is a real security step (today any agent can read any project's secrets) but its
cost spans every project and the framework, and no incident since 2026-10-22 has come from the missing user
boundary. Revisit isolation when one of these holds: (1) a second host or outside contributor shares the machine;
(2) an agent reads or writes another project's files in an incident; (3) AEF's mixed-user defects (T-5814 and
kin) are fixed, which lowers the pilot's cost. If the operator wants evidence first, option B's single-project
pilot is the cheapest way to measure the migration.

## Sources

- `docs/reports/T-3549-incident/synthesis-six.md` items 5, 6, 8-10; T-3549 Decisions 2026-10-22
- T-3620 commit bd83438c8 (transient tmux units); T-3806 (per-project servers on); T-3550, T-3551, T-3552
- Live measurements on .107, 2026-12-13 (commands in the table)
