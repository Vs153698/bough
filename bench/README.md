# Native trial on the 8 GiB M2

Run `python3 bench/native.py --previous /absolute/path/to/previous/bough --trials 3` with the VM off. Each run prints JSON measurements to standard output. The previous executable was the installed Bough before this upgrade. The same new sampler measured both versions. Fresh temporary Git repositories alternated build order. Each trial opened a dashboard server and two simultaneous shell agents, two Redis 7.2.5 instances and PostgreSQL 14.17. The workers modified separate checkouts, verified Redis keys, ran Git diffs and queried 10,000 generated rows in a transaction. No model calls or browser tabs were part of the trial.

| Median | Previous | Current |
|---|---:|---:|
| Fresh worktrees through first completed batch | 1463 ms | 1138 ms |
| Warm batch, 15 observations | 87.8 ms | 47.9 ms |
| Wake batch after 5 seconds idle | 212 ms | 135 ms |
| Dashboard alone | 1.47 MiB | 1.45 MiB |
| After warm batch | 28.07 MiB | 28.02 MiB |
| After opt-in sleep | 7.14 MiB | 7.24 MiB |
| Mac used estimate after warm batch | 6761 MiB | 6754 MiB |
| VM | 0 | 0 |

Both runs used an accelerated three-second idle threshold. The default keeps services awake. Cold refers to fresh data and worktrees with ordinary OS caches. The dashboard was ready before timing. The client retries Redis LOADING errors identically in both builds. Mac pressure was at warning throughout warm samples. Timing ranges overlap, and host swap activity varied. These are snapshots, not peaks or evidence of sustained gains. No Docker or VM comparison was run.

The Mac estimate sums anonymous, wired and compressor pages. It already includes Bough and unrelated apps. The separate attributed number sums macOS physical footprints once per identified PID across dashboard, native servers, agents and the profile VM. Shared OS helpers can remain unattributed. The CLI groups dashboard descendants with the server when it lacks individual service handles. Unknown VM ownership or missing PID readings withhold a complete total. Linux working sets and native RSS charts are diagnostic only.

Targets are under 20 MiB for the idle manager and under 40 MiB for this sleeping fixture. Real coding clients, application datasets and VM workloads require separate measurements.
