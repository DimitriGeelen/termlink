# T-3669 forward-once: proving run (E-35, H-24 forward part)

Date: 2026-12-08. Test: `crates/termlink-sidecar/tests/t3669_forward_soak.rs`.
Command: `cargo build -p termlink && cargo test -p termlink-sidecar --release --test t3669_forward_soak soak_e35 -- --ignored --nocapture`
(`T3669_FORWARDS`, `T3669_SEED` override size and seed; default 1000 and 20261208).

## What the run does

One throwaway hub. `fx-s` sends role mail to `fx-y`. `fx-y`, `fx-x`, `fx-z` are three agents of one
project, each with its own store, sender, receiver, deliverer, forwarder (forwarding on) and session
transcript. The true main moves every 50 messages; each sidecar learns of it at its own next lease read.
A kill drops the sidecar's objects where they stand and reopens them from disk. Faults: store write
steps, deliver kill points, forward kill points, forced and plain restarts, forward posts whose reply is
lost, posts with no answer (some past the one-minute deadline), posts the hub refuses, frames the harness
drops. A message counts as handed over when its frame is in a session transcript.

Limits: in the 1000-forward runs the lease VIEW is set by the test; the run on a really claimed lease is below.
Kills are at the listed kill points and at step boundaries, not at arbitrary instructions. One seed.

## Results

| run | build | messages | forwarded | lease moves | kills | lost replies (messages) | handed over twice | lost after STORED |
|---|---|---|---|---|---|---|---|---|
| 1 | before the fix | 1211 | 1010 | 24 | 156 | 205 | 0 | **1** |
| 2 | before the fix | 1351 | 1005 | 27 | 205 | 131 | 0 | **20** |
| 3 | fixed (f36f605b4) | 1471 | 1011 | 29 | 159 | 241 | 0 | 0 |

Run 3 also: chains broken 0; record with other than one HANDED_OVER 0; stored forward without VIA 0
(E-143); sender record without exactly one HANDED_OVER 0; 254 messages reopened after a stale forward;
126 messages UNCERTAIN at some point, all settled. Raw result lines: `.context/working/t3669/soak-1000*.log`
(not committed).

## Run on a really claimed lease

`cargo test -p termlink-sidecar --release --test t3669_forward_soak soak_e35_real -- --ignored --nocapture`
(default 300 forwards). Every sidecar's view is a read of the hub's main-lease topic through the client
the `termlink main` verbs use; the main moves by the holder's release and the next agent's claim (lease
120 s, quiet and cooldown 300 ms, the holder renews at its lease reads); between the two nobody is main.

| build | messages | forwarded | real lease moves | kills | lost replies (messages) | handed over twice | lost after STORED |
|---|---|---|---|---|---|---|---|
| c9ded34e9 + this test | 412 | 312 | 8 | 43 | 63 | 0 | 0 |

Also 0 broken chains, 0 stored forwards without VIA, 0 sender records without exactly one HANDED_OVER;
25 messages reopened after a stale forward; 141 handed over, once each, at an agent that was not main at
that moment (100 in total at the forwarder Y, which includes the vacant gaps between release and claim).
Limit: three sidecars in one test process on a throwaway hub, not the installed daemons.

## After operator ruling C on CR-8.9 (2026-12-09, build 8c5a96a47)

Forward at arrival and on a lease change; role mail held for the first lease read after a start (at most 30 s);
fallback delivery shown. The run now also runs the forwarder at arrival (70 % of the times it is due).

| run | messages | forwarded | lease moves | kills | lost replies (messages) | handed over twice | lost after STORED | handed over at an agent not main then |
|---|---|---|---|---|---|---|---|---|
| 1000 forwards, view set by the test | 1139 | 1025 | 22 | 133 | 272 | 0 | 0 | 159 (14 %; before: 317 of 1471, 22 %) |
| real lease | 349 | 324 | 6 real | 28 | 51 | 0 | 0 | 41 (12 %; before: 141 of 412, 34 %) |

Both: 0 broken chains, 0 stored forwards without VIA, 0 sender records without exactly one HANDED_OVER. Full
sidecar and hub suites after it: 60 result lines ok, 0 failed. The share handed over at a non-main agent fell but
is not zero: a lagging lease view and a main that lost the lease after accepting a forward remain (T-3930), and one
seed does not make the two percentages a measurement of the change.

## The defect the run found

A FORWARD_STALE notice reached the forwarder while its own post of that forward was still unanswered
(reply lost). The forwarder had no FORWARDED line for the named id, treated the notice as not its own
and consumed it. Its next tick recorded the forward as final at an agent that had already turned it
away. All 21 losses of runs 1 and 2 show this record (run 2 dumped each: `stage-ignored` at the
forwarder, FORWARD_STALE at the target, no FORWARD_READMIT). Fix: the notice is kept (the pass stalls on
it) until the forwarder settles the post, then the copy is reopened. Test:
`a_stale_notice_that_arrives_while_the_forward_post_is_unanswered_is_not_dropped` (fails before, passes after).

## Found while designing the run (slice 4, 4acf7d4fe)

With forwarding on and the lease on another agent, the agent's own session pulled role mail at its next
tool call, before the forwarder's 30 s tick. The hand-over now leaves such mail for the forwarder
(`forward::reserved`). Local delivery remains for: unknown, stale or vacant lease; switch off; an
unwritable intent (E-165); three stale reopenings; three refused posts.

## Control mutants (150 forwards each)

| mutant | result |
|---|---|
| A: a stale forward is also admitted at the old main (E-35.5) | caught: 7 handed over twice |
| B: at the deadline the forward is abandoned and offered at the forwarder (E-35.6 control) | survived: the copy stays reserved for the forwarder, is forwarded under a new id, the main drops the repeat |
| D: start-up recovery closes forward claims as orphans | survived: the open intent blocks local hand-over anyway |
| F: forward id without the attempt number | survived at this size (needs a re-forward to the same agent and generation); caught by the slice-2 test |

Only A counts as a caught control for this run.

## Observation, not a failure

In run 3, 317 of 1471 messages were handed over at an agent that was not the true main at that moment
(477 in total at the forwarder Y). Each was handed over exactly once. Causes: a restarted sidecar whose
lease is still unknown delivers locally; a view that lags the true main; a message admitted at a main
that then lost the lease (a forward is never forwarded again).

## Unit mutant list (2026-12-09, against tests/t3669_forward.rs, rebuilt per mutant)

17 mutants, one per rule: 16 killed, 1 equivalent (first pass: killed 15 of 17; the two survivors each showed a
test gap or an equivalent mutant).

| mutant | killed by |
|---|---|
| M01 a stale forward is also admitted at the old main (E-33, E-35.5) | e33, e34, stale-notice test |
| M02 at the deadline the forward is abandoned and offered at the forwarder (E-35.6) | uncertain test, settle test |
| M03 the forward is posted although the intent could not be written (E-165) | e165 |
| M04 no alarm on hand-over records from two agents (E-143) | e143 |
| M05 a forward without VIA is never shown (E-143) | e143, after the test stated the five-minute bound itself |
| M06 the hand-over does not leave role mail for the forwarder (CR-8.9) | reservation test, refused-three-times test |
| M07 no hold for the first lease read after a start (CR-8.9) | hold test |
| M08 a stale notice for a forward whose post is unanswered is dropped | stale-notice test |
| M09 the forward id does not carry the attempt | e34 |
| M10 a forward that is not UNCERTAIN can be settled by hand (CR-8.8) | settle test |
| M11 a forward is forwarded again (hop rule) | equivalent, not counted: the hop rule is enforced at the forwarder, by the missing original signature of a forwarded copy, and by the receiver's hop check |
| M12 a refused forward is tried without limit | refused-three-times test |
| M13 reopened without limit | e33.6 |
| M14 forwarding ignores its switch | switch test, reservation test |
| M15 a forward for a lease this agent does not hold is admitted without telling anyone | e33, e33.6, stale-notice test |
| M16 the fallback delivery on an unknown lease is silent | hold test |
| M17 a forward is not due at arrival | hold test |

Test added from the list: a former main with forwarding on still hands over a forward it accepted (e32).
